import argparse
import hashlib
import importlib
import importlib.util
import json
from pathlib import Path
import struct
import sys

P = Path(__file__).resolve().parents[1]
W = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts')
STRUCTURAL_PATH = P/'scripts/c089_event_object_admission.py'
STRUCTURAL_SHA256 = '0020aad35a1875544bf3037744dcc95c111f2d53107a4f216698c6f27f9f7e8a'
STORAGE_PATH = P/'scripts/c058_event_machine_audit_02.py'
STORAGE_SHA256 = 'b3aab927b19a26eb6db95396af4c1cb754258f15d830a692e23db36afdb8c619'
PREFIX_PATH = W/'c044_process_admission_audit.py'
PREFIX_SHA256 = 'bcb68d36c54a36b95ab0cfcd96d77ca8c026aab030024a76c10bab998baa5160'
WITNESS_PATH = P/'scripts/c090_event_witness.py'
WITNESS_SHA256 = '34df8267db3521662b301c9931fecfad17be2827539f4b37f64d7a14b392709d'
FACTS_PATH = P/'artifacts/development-C090/PHYSICAL_CONTEXT_FACTS_01.json'
FACTS_SHA256 = '891c1c10acaf0efc527b5f18ca95c5235687986959baf910c743abaac5694084'
PINNED = {
    str(STRUCTURAL_PATH): STRUCTURAL_SHA256,
    str(P/'scripts/c088_event_object_admission.py'): 'a9d65ad3e8a168fc11dc6c792c3c12f314f51f96da0e9e77a094ed8c21de4713',
    str(P/'scripts/c086_event_object_admission.py'): 'b73e453521fc7237d92f1bcdcd9bb796938b9c0440f22286258ce72e50c2f5f0',
    str(STORAGE_PATH): STORAGE_SHA256,
    str(PREFIX_PATH): PREFIX_SHA256,
    str(W/'c037_frame_audit.py'): '0c58d94919e7510b474efb0317edbd6f2669abf4e857e02835adae6a77d189e5',
    str(W/'c038_stack_alias_audit.py'): '507fa6510a84e21037484dc00ca6d2b4e829e3e4ab8446ea265cf172630a8fc1',
    str(W/'c039_instruction_bindings.py'): '3f25d7341c3a60524a3e42d60b77dcaade53fe38fe447ee52a19d7c2f5d376e7',
    str(W/'c040_read_address_audit.py'): 'bb7c7eede28597f5fd4153ff81d845829ab565d46164ea3b8215d0cfe4e6d691',
    str(W/'c041_static_query_audit.py'): 'c8404f613a22838f15cc5ba9bbdbfe37e55366af04f0ed74dfa2b8a660d30781',
}
PROFILE_LAYOUTS = {
    'incoming': {'bytes':44,'parameter_offset':20,'report_offset':28,'fingerprint':12439219,'states':1,'context_bytes':48,'saved_mode_offset':24,'mode_offset':28,'private_report_offset':32},
    'computed': {'bytes':44,'parameter_offset':20,'report_offset':28,'fingerprint':12575451,'states':1,'context_bytes':48,'saved_mode_offset':24,'mode_offset':28,'private_report_offset':32},
    'latched': {'bytes':48,'parameter_offset':24,'report_offset':32,'fingerprint':13207594,'states':2,'context_bytes':56,'saved_mode_offset':32,'mode_offset':36,'private_report_offset':40},
}
EVENT_FRAMES = {('incoming',0):(312,240),('computed',0):(312,240),('latched',0):(344,256),('incoming',3):(104,0),('computed',3):(104,0),('latched',3):(120,0)}
SELECTED_FUNCTIONS = ('aud_query_events','aud_process_events')
MASK64 = (1<<64)-1
LIMITS = {'calls':512,'steps_per_call':500000,'steps_per_campaign':5000000,'events_per_call':32768}
COUNTS = {'positive_profiles':6,'baseline_calls':144,'baseline_successful_frames':30,'negative_controls':12,'control_probe_calls':12,'total_calls':156}
BUDGETS = {'call_limit':512,'per_call_step_limit':500000,'aggregate_step_limit':5000000,'role_report_cap_bytes':2097152,'control_failure_cap_bytes':262144}
ALLOWED = set('mov movabs movzx movd movss movaps movups xorps lea cmp test add sub and or xor shl inc dec imul cmovb cmovae je jne jb jae jbe ja jmp seta setae setb setbe sete setne nop push pop stmxcsr ldmxcsr ret'.split())


class PrerequisiteError(RuntimeError):
    pass


class InterpreterError(RuntimeError):
    def __init__(self,reason,pc=None,function=None,calls=None,instruction_steps=None):
        self.reason,self.pc,self.function = reason,pc,function
        self.calls,self.instruction_steps = calls,instruction_steps
        super().__init__('C090 interpreter refused: '+reason+' [function='+str(function)+', pc='+str(pc)+']')


def sha(raw): return hashlib.sha256(raw).hexdigest()


def need(ok,reason):
    if not ok: raise PrerequisiteError(reason)


def normal_module(path,digest):
    need(sys.dont_write_bytecode,'Python -B required before immutable definition imports')
    path = Path(path)
    need(sha(path.read_bytes()) == digest,'exact definition source '+str(path))
    name,previous = path.stem,list(sys.path)
    try:
        sys.path.insert(0,str(path.parent))
        if name in sys.modules:
            need(Path(sys.modules[name].__file__).resolve() == path.resolve(),'cached definition origin')
        spec = importlib.util.find_spec(name)
        need(spec is not None and Path(spec.origin).resolve() == path.resolve(),'normal definition origin')
        module = importlib.import_module(name)
        need(Path(module.__file__).resolve() == path.resolve(),'loaded definition origin')
        return module
    finally: sys.path[:] = previous


def providers():
    for path,digest in PINNED.items():
        need(sha(Path(path).read_bytes()) == digest,'complete physical provider closure '+path)
    structural = normal_module(STRUCTURAL_PATH,STRUCTURAL_SHA256)
    modules = structural._modules()
    prefix = normal_module(PREFIX_PATH,PREFIX_SHA256)
    storage = normal_module(STORAGE_PATH,STORAGE_SHA256)
    return structural,modules,prefix,storage


def dependencies():
    structural,modules,prefix,storage = providers()
    inherited = structural.dependencies()
    need(all(PINNED.get(path) == digest for path,digest in inherited.items()),'exact C089 dependency closure')
    need(sha(WITNESS_PATH.read_bytes()) == WITNESS_SHA256 and sha(FACTS_PATH.read_bytes()) == FACTS_SHA256,'fixed witness and physical-facts sources')
    return {**PINNED,str(WITNESS_PATH):WITNESS_SHA256,str(FACTS_PATH):FACTS_SHA256}


def witness_module():
    return normal_module(WITNESS_PATH,WITNESS_SHA256)


def machine_type(modules,prefix,storage):
    query = modules['c041_static_query_audit']
    numeric = modules['c040_read_address_audit']
    class Machine(query.Machine):
        STATE,OUTPUT,QUERY,EVENTS,STACK = 0x200000,0x300000,0x400000,0x600000,0x800008
        def __init__(self,rows,functions,literals,profile,optimization,budget):
            need(profile in PROFILE_LAYOUTS and type(optimization) is int and (profile,optimization) in EVENT_FRAMES,'closed event VM role')
            need(type(budget) is dict and set(budget) == {'calls','instruction_steps'} and all(type(v) is int and v>=0 for v in budget.values()),'explicit prior campaign counters')
            need(budget['calls'] < LIMITS['calls'] and budget['instruction_steps'] < LIMITS['steps_per_campaign'],'remaining finite campaign budget')
            self.profile_name,self.optimization = profile,optimization
            self.rows = {row['offset']:row for row in rows}
            self.functions = {row['name']:row for row in functions}
            need(len(self.rows) == len(rows) and len(self.functions) == 10 and all(name in self.functions for name in SELECTED_FUNCTIONS),'admitted ten-function map')
            depth,offset = EVENT_FRAMES[profile,optimization]
            layout = PROFILE_LAYOUTS[profile]
            need(self.functions['aud_process_events']['maximum_depth_bytes'] == depth,'source-bound event-frame depth')
            self.public_layout = {key:layout[key] for key in ('bytes','parameter_offset','report_offset','fingerprint')}
            self.private_layout = {'context_base':self.STACK-depth+offset,'context_bytes':layout['context_bytes'],'frame_depth':depth,'context_offset':offset,'state_offsets':[4*i for i in range(layout['states'])],'saved_mode_offset':layout['saved_mode_offset'],'mode_offset':layout['mode_offset'],'report_offset':layout['private_report_offset']}
            self.memory,self.regions,self.guards,self.slack_words = {},[],{},{}
            for ordinal,(label,start,length,writable) in enumerate((('state',self.STATE,48,True),('output',self.OUTPUT,256,True),('query',self.QUERY,48,True),('events',self.EVENTS,128,False))):
                self.map(label+'-left-guard',start-4,4,False)
                self.map(label,start,length,writable)
                self.map(label+'-right-guard',start+length,4,False)
                for side,address in enumerate((start-4,start+length)):
                    self.guards[address] = 0xC0901001+2*ordinal+side
                    self.raw(address,4,self.guards[address])
            if layout['bytes'] == 44:
                self.slack_words[self.STATE+44] = 0xA5A50001
                self.raw(self.STATE+44,4,0xA5A50001)
            self.bindings,self.literal_addresses,self.readonly_ranges = literals,{},[]
            mapped = {}
            for pc,binding in literals.items():
                key = binding['section_index'],binding['target_offset']
                if key not in mapped:
                    first = 0x900000+0x1000*binding['section_index']+binding['target_offset']
                    need(first%16 == 0 and binding['alignment_bytes'] >= 16 and binding['width'] == 16,'aligned bound literal virtual address')
                    self.map('literal-'+str(binding['section_index']),first,16,False)
                    self.raw(first,16,int.from_bytes(bytes.fromhex(binding['hex']),'little'))
                    mapped[key] = first
                    self.readonly_ranges.append((first,16))
                self.literal_addresses[pc] = mapped[key]
            self.call_count,self.instruction_steps = budget['calls'],budget['instruction_steps']
            self.starting_budget = dict(budget)
            self.visited,self.read_sites,self.write_sites = set(),set(),set()
            self.events,self.mode_events,self.normalization_events = [],[],[]
            self.case_records,self.case_labels = [],()
        def map(self,*args): return storage.Machine.map(self,*args)
        def raw(self,*args): return storage.Machine.raw(self,*args)
        def words(self,*args): return storage.Machine.words(self,*args)
        def put_words(self,*args): return storage.Machine.put_words(self,*args)
        def external_bytes(self): return bytes(self.memory[address] for address in sorted(self.memory))
        def require(self,ok,reason):
            if not ok: raise InterpreterError(reason,getattr(self,'pc',None),getattr(self,'function_name',None),self.call_count,self.instruction_steps)
        def record(self,kind,address,width,value,region):
            self.require(len(self.events) < LIMITS['events_per_call'],'bounded per-call access trace')
            self.events.append((kind,self.pc,address,width,value,self.steps,region,self.mxcsr))
            self.trace.update(kind.encode()+struct.pack('<QQBI',self.pc,address,width,self.mxcsr)+value.to_bytes(width,'little'))
        def stack_access(self,address,width,write=False,value=0,save=False):
            result = prefix.Machine.stack_access(self,address,width,write,value,save)
            self.record('write' if write else 'read',address,width,result,'stack')
            return result
        def memory_access(self,operand,write=False,value=0):
            width = operand['width']//8
            self.require(width in (1,4,8,16),'closed raw memory widths')
            if operand['base'] == 'rip':
                self.require(not write and width == 16 and self.pc in self.bindings,'bound readonly literal access')
                address = self.literal_addresses[self.pc]
            else: address = self.address(operand)
            self.require(0 <= address <= MASK64-width+1,'nonwrapping synthetic memory interval')
            if self.mnemonic == 'movaps': self.require(width == 16 and address%16 == 0,'aligned MOVAPS memory operand')
            if self.local is not None and self.local[0] <= address and address+width <= self.local[0]+self.local[1]:
                return self.stack_access(address,width,write,value)
            if (address,width) in ((self.STACK+40,8),(self.STACK+48,4)):
                self.require(not write and self.function_name == 'aud_process_events','exact read-only event caller argument windows')
                self.require(all(address+i in self.defined for i in range(width)),'defined incoming caller argument')
                result = int.from_bytes(bytes(self.stack[address+i] for i in range(width)),'little')
                self.record('read',address,width,result,'caller')
                return result
            self.require(address+width <= self.STACK-4096 or address >= self.STACK+64,'no saved/return/shadow or other caller-stack access')
            if write and self.function_name == 'aud_process_events' and self.event_count:
                self.require(address+width <= self.event_pointer or self.event_pointer+12*self.event_count <= address,'active event interval is readonly even through aliases')
            selected = [(label,start,length,writable) for label,start,length,writable in self.regions if start <= address and address+width <= start+length]
            self.require(len(selected) == 1,'owned complete synthetic memory interval')
            label,start,length,writable = selected[0]
            self.require('guard' not in label and (not write or writable),'callee cannot access guards or write readonly storage')
            self.require(all(address+i in self.memory for i in range(width)),'initialized external memory')
            if write:
                result = value&((1<<(8*width))-1)
                self.raw(address,width,result)
                self.write_sites.add(self.pc)
            else:
                result = self.raw(address,width)
                self.read_sites.add(self.pc)
            self.record('write' if write else 'read',address,width,result,label)
            return result
        def push(self,operand):
            if operand['name'] in numeric.NAMES and numeric.NAMES.index(operand['name']) in numeric.NV:
                return prefix.Machine.push(self,operand)
            self.require(self.frame['allocation_bytes'] == self.frame['maximum_depth_bytes'] == 8 and not self.frame['pushed_nonvolatile'] and self.local is None and self.registers[4] == self.STACK,'one local PUSH allocation')
            value = self.read(operand)
            self.registers[4] -= 8
            self.stack_access(self.registers[4],8,True,value,True)
            self.local = self.registers[4],8
        def pop(self,operand):
            if self.saved: return prefix.Machine.pop(self,operand)
            self.require(self.local == (self.STACK-8,8) and self.registers[4] == self.STACK-8 and not self.frame['pushed_nonvolatile'],'one local POP release')
            value = self.stack_access(self.registers[4],8)
            self.write(operand,value)
            self.local = None
            self.registers[4] += 8
        def arithmetic(self,m,args):
            bits = args[0]['width'];mask = (1<<bits)-1
            left = self.read(args[0]);right = self.read(args[1]) if len(args) == 2 else 1
            self.require(0 <= left <= mask and 0 <= right <= mask,'integer operand extent')
            if m in ('cmp','sub','dec'):
                value = (left-right)&mask
                if m != 'dec': self.cf = left < right
            elif m in ('add','inc'):
                value = (left+right)&mask
                if m != 'inc': self.cf = left+right > mask
            elif m in ('and','test'): value,self.cf = left&right,False
            elif m == 'or': value,self.cf = left|right,False
            elif m == 'xor': value,self.cf = left^right,False
            else:
                count = right&(63 if bits == 64 else 31)
                self.require(count in (1,2),'closed SHL count')
                value,self.cf = (left<<count)&mask,bool(left>>(bits-count)&1)
            self.zf = value == 0
            stack_write = args[0].get('name') == 'rsp' and m not in ('cmp','test')
            if stack_write:
                if m == 'sub':
                    self.require(self.local is None and right == self.frame['allocation_bytes'] and self.push_count == len(self.frame['pushed_nonvolatile']) and value == self.STACK-self.frame['maximum_depth_bytes'],'exact frame allocation')
                    self.local = value,right
                elif m == 'add':
                    self.require(self.local == (left,right) and right == self.frame['allocation_bytes'],'exact local frame release')
                    self.local = None
                else: self.require(False,'no other RSP arithmetic')
            if m not in ('cmp','test'): self.write(args[0],value)
        def run(self):
            while True:
                self.require(self.frame['begin'] <= self.pc < self.frame['end'] and self.pc in self.rows,'owned selected-function fetch')
                self.require(self.steps < LIMITS['steps_per_call'] and self.instruction_steps < LIMITS['steps_per_campaign'],'finite local and shared instruction budget')
                row = self.rows[self.pc];m,args = row['mnemonic'],row['operands']
                self.require(m in ALLOWED,'closed admitted event instruction family')
                self.steps += 1;self.instruction_steps += 1;self.visited.add(self.pc)
                self.mnemonic = m
                self.trace.update(struct.pack('<QQ',self.pc,self.registers[0]))
                following = self.pc+row['size']
                if m == 'nop': pass
                elif m in ('mov','movabs','movzx','movaps','movups'): self.write(args[0],self.read(args[1]))
                elif m == 'movd': self.write(args[0],self.read(args[1])&0xffffffff)
                elif m == 'movss':
                    value = self.read(args[1])&0xffffffff
                    if args[0]['kind'] == args[1]['kind'] == 'reg': value |= self.read(args[0])&~0xffffffff
                    self.write(args[0],value)
                elif m == 'xorps': self.write(args[0],self.read(args[0])^self.read(args[1]))
                elif m == 'lea': self.write(args[0],self.address(args[1]))
                elif m == 'push': self.push(args[0])
                elif m == 'pop': self.pop(args[0])
                elif m in ('cmovb','cmovae'):
                    source = self.read(args[1])
                    self.write(args[0],source if self.condition(m[4:]) else self.read(args[0]))
                elif m == 'imul':
                    bits = args[0]['width'];mask = (1<<bits)-1
                    self.require(bits == 64 and len(args) == 3,'closed three-operand IMUL')
                    left,right = self.read(args[1]),self.read(args[2])
                    signed = lambda value:value-(1<<bits) if value&(1<<(bits-1)) else value
                    product = signed(left)*signed(right);result = product&mask
                    self.write(args[0],result);self.cf = product != signed(result);self.zf = None
                elif m in ('cmp','test','add','sub','and','or','xor','shl','inc','dec'): self.arithmetic(m,args)
                elif m.startswith('set'):
                    before = self.read(args[0]) if args[0]['kind'] == 'reg' else None;result = int(self.condition(m[3:]))
                    self.write(args[0],result)
                    self.normalization_events.append((m,self.pc,self.steps,before,result,self.zf))
                elif m == 'jmp': following = args[0]['value']
                elif m.startswith('j'):
                    if self.condition(m[1:]): following = args[0]['value']
                elif m == 'stmxcsr':
                    self.mode_events.append(('save',self.steps,self.pc,self.mxcsr));self.write(args[0],self.mxcsr)
                elif m == 'ldmxcsr':
                    self.mxcsr = self.read(args[0]);self.require(0 <= self.mxcsr <= 0xffff,'MXCSR reserved bits')
                    self.mode_events.append(('load',self.steps,self.pc,self.mxcsr))
                elif m == 'ret':
                    self.require(self.local is None and not self.saved and self.registers[4] == self.STACK,'complete physical stack restoration')
                    self.require(all(self.registers[i] == self.initial_registers[i] for i in numeric.NV) and self.xmm[6:] == self.initial_xmm[6:],'GPR/XMM nonvolatile restoration')
                    self.require(self.mxcsr == self.entry_mxcsr,'complete caller MXCSR restoration')
                    return self.registers[0]&0xffffffff
                else: self.require(False,'unmodeled admitted instruction')
                self.require(self.STACK-self.frame['maximum_depth_bytes'] <= self.registers[4] <= self.STACK,'actual physical frame depth')
                self.pc = following
        def call_evidence(self,admitted,result,error):
            return {**self.current_call,'admitted_to_interpreter':admitted,'returned':error is None,'status':result,'pc':self.pc,'instruction':self.rows.get(self.pc),'local_steps':self.steps,'aggregate_calls':self.call_count,'aggregate_instruction_steps':self.instruction_steps,'local_campaign_calls':self.call_count-self.starting_budget['calls'],'local_campaign_steps':self.instruction_steps-self.starting_budget['instruction_steps'],'events':list(self.events),'mode_events':list(self.mode_events),'normalization_events':list(self.normalization_events),'trace_sha256':self.trace.hexdigest(),'registers':list(self.registers) if admitted else None,'xmm':list(self.xmm) if admitted else None,'flags':{'cf':self.cf,'zf':self.zf} if admitted else None,'mxcsr':self.mxcsr if admitted else None,'live_local':self.local if admitted else None,'saved_nonvolatile':list(self.saved) if admitted else None,'defined_stack':[[address,self.stack[address]] for address in sorted(self.defined)] if admitted else [],'external_bytes_hex':self.external_bytes().hex(),'exception':None if error is None else {'type':type(error).__name__,'reason':str(error)},'actual_effects_only':True,'runtime_DSP_evidence':False}
        def call(self,name,rcx=0,rdx=0,r8=0,r9=0,event_pointer=0,event_count=0,caller_mxcsr=0x1f80):
            ordinal = self.call_count-self.starting_budget['calls']
            self.current_call = {'function':name,'case_label':self.case_labels[ordinal] if ordinal < len(self.case_labels) else None,'arguments':{'rcx':rcx,'rdx':rdx,'r8':r8,'r9':r9,'event_pointer':event_pointer,'event_count':event_count,'caller_mxcsr':caller_mxcsr},'prior_budget':{'calls':self.call_count,'instruction_steps':self.instruction_steps}}
            self.function_name,self.pc,self.steps = name,None,0
            self.events,self.mode_events,self.normalization_events = [],[],[]
            self.trace = hashlib.sha256()
            admitted = False
            try:
                self.require(name in SELECTED_FUNCTIONS and self.call_count < LIMITS['calls'],'selected call and shared call budget')
                self.require(all(type(v) is int and 0 <= v <= MASK64 for v in (rcx,rdx,r8,r9,event_pointer,event_count)) and type(caller_mxcsr) is int and 0 <= caller_mxcsr <= 0xffff,'raw call argument widths')
                self.frame = self.functions[name]
                self.call_count += 1
                self.event_pointer,self.event_count = event_pointer,event_count&0xffffffff
                self.registers = [((0x1357000000000000+(i+1)*0x101010101010101)&MASK64) for i in range(16)]
                for reg,value in ((1,rcx),(2,rdx),(8,r8),(9,r9),(4,self.STACK)): self.registers[reg] = value
                self.initial_registers = self.registers[:]
                self.xmm = [((i+1)*0x102030405060708090a0b0c0d0e0f)&((1<<128)-1) for i in range(16)]
                self.initial_xmm = self.xmm[:]
                self.cf,self.zf = None,None
                self.stack = {address:0xa5 for address in range(self.STACK-4096,self.STACK+64)}
                self.defined = set()
                for address,width,value in ((self.STACK+40,8,self.event_pointer),(self.STACK+48,4,self.event_count)):
                    for i,byte in enumerate(value.to_bytes(width,'little')): self.stack[address+i] = byte;self.defined.add(address+i)
                self.local,self.saved,self.push_count = None,[],0
                self.pc = self.frame['begin']
                self.entry_mxcsr,self.mxcsr = caller_mxcsr,caller_mxcsr
                admitted = True
                result = self.run()
            except BaseException as error:
                fault = error if isinstance(error,InterpreterError) or not isinstance(error,Exception) else InterpreterError(str(error),self.pc,name,self.call_count,self.instruction_steps)
                record = self.call_evidence(admitted,None,fault)
                record['original_exception'] = {'type':type(error).__name__,'reason':str(error)}
                self.case_records.append(record)
                fault.call_evidence = record
                if fault is error: raise
                raise fault from error
            self.last_result = {'function':name,'status':result,'steps':self.steps,'aggregate_calls':self.call_count,'aggregate_instruction_steps':self.instruction_steps,'trace_sha256':self.trace.hexdigest(),'caller_mxcsr':caller_mxcsr,'final_mxcsr':self.mxcsr}
            self.case_records.append(self.call_evidence(True,result,None))
            return result
    return Machine


def construct(object_bytes,listing,profile,optimization,structural_report,budget):
    structural,modules,prefix,storage = providers()
    need((profile,optimization) in EVENT_FRAMES,'closed constructor role')
    report = structural_report
    need(report.get('status') in ('C088_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS','C089_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS') and report.get('object_sha256') == sha(object_bytes) and report.get('listing_sha256') == sha(listing.encode()) and (report.get('profile'),report.get('optimization')) == (profile,optimization),'authenticated structural-report identities supplied by frozen input')
    need(report.get('function_count') == 10 and report.get('structural_only') is True and report.get('machine_semantic_admission') is False,'retained structural-only prerequisite')
    coff = structural._coff(object_bytes)
    rows = structural._decode(coff,listing,modules)
    need(len(rows) == report['decoded_instruction_rows'] and {frame['begin']:frame['name'] for frame in report['functions']} == coff['functions'],'same structural decoded rows and all ten COFF function identities')
    functions = report['functions']
    literals = modules['c041_static_query_audit'].literals(object_bytes,rows,functions)
    machine = machine_type(modules,prefix,storage)(rows,functions,literals,profile,optimization,budget)
    return machine,structural,modules


CONTROL_EXPECTATIONS = {
    'incoming-first-root': {'profiles':['incoming'],'case_id':'event-one','reason':'incoming first completion root','discriminator_kind':'first-completion-root'},
    'computed-first-root': {'profiles':['computed'],'case_id':'event-one','reason':'computed first completion root','discriminator_kind':'first-completion-root'},
    'latched-previous-ack': {'profiles':['latched'],'case_id':'event-whole','reason':'latched incoming acknowledgement captures','discriminator_kind':'previous-acknowledgement'},
    'late-invalid-index': {'profiles':['incoming','computed','latched'],'case_id':'late-index','reason':'late-invalid transactional refusal','discriminator_kind':'late-invalid-transaction'},
}
PATCHES = {
    ('incoming',0): {'incoming-first-root':(0x1037,'4183ca01','4183ca03'),'late-invalid-index':(0xd05,'83f902','83f903')},
    ('computed',0): {'computed-first-root':(0x100e,'c784241001000003000000','c784241001000001000000'),'late-invalid-index':(0xce5,'83f902','83f903')},
    ('latched',0): {'latched-previous-ack':(0x10b4,'66410f7ee1','66410f7ed1'),'late-invalid-index':(0xd55,'83f902','83f903')},
    ('incoming',3): {'incoming-first-root':(0x825,'438d6c3601','438d6c3603'),'late-invalid-index':(0x6d6,'4183fc01','4183fc02')},
    ('computed',3): {'computed-first-root':(0x7f3,'c744242003000000','c744242001000000'),'late-invalid-index':(0x746,'4183fc01','4183fc02')},
    ('latched',3): {'latched-previous-ack':(0x83d,'f30f114c242c','f30f115c242c'),'late-invalid-index':(0x6d6,'4183fc01','4183fc02')},
}


def mutations(object_bytes,listing,profile,optimization):
    structural,modules,prefix,storage = providers()
    need((profile,optimization) in PATCHES,'closed semantic mutation role')
    coff = structural._coff(object_bytes)
    rows = structural._decode(coff,listing,modules)
    by_pc = {row['offset']:row for row in rows}
    results = []
    for label,(pc,old_hex,new_hex) in PATCHES[profile,optimization].items():
        old,new = bytes.fromhex(old_hex),bytes.fromhex(new_hex)
        need(len(old) == len(new) and pc in by_pc and by_pc[pc]['bytes'] == old_hex and profile in CONTROL_EXPECTATIONS[label]['profiles'],'one exact same-extent semantic mutation anchor')
        at = coff['text']['raw']+pc
        need(object_bytes[at:at+len(old)] == old,'physical original mutation anchor')
        changed = bytearray(object_bytes);changed[at:at+len(new)] = new
        changed = bytes(changed)
        decoder = structural._decoder_type(modules['c039_instruction_bindings'])(changed[coff['text']['raw']:coff['text']['raw']+coff['text']['size']])
        changed_rows = []
        while decoder.at < len(decoder.code): changed_rows.append(decoder.row())
        shown = structural._synthetic_listing(changed_rows)
        results.append({'label':label,**CONTROL_EXPECTATIONS[label],'object':changed,'listing_override':shown,'listing_origin':'SYNTHETIC_CONTROL_LISTING','patch':{'pc':pc,'old_hex':old_hex,'new_hex':new_hex}})
    return results


def _coverage(machine):
    selected = {row for name in SELECTED_FUNCTIONS for row in machine.rows if machine.functions[name]['begin'] <= row < machine.functions[name]['end']}
    exercised = selected&machine.visited
    return {'selected_instruction_sites':len(selected),'exercised_selected_instruction_sites':len(exercised),'exercised_site_offsets':sorted(exercised),'unvisited_selected_instruction_sites':sorted(selected-exercised),'unexercised_exports':[name for name in machine.functions if name not in SELECTED_FUNCTIONS],'all_export_coverage_claimed':False}


def _run_witness(machine,witness,profile,optimization,only_case=None):
    machine.case_labels = witness.CASE_IDS if only_case is None else (only_case,)
    try: return witness.run(machine,profile,optimization,only_case=only_case)
    except BaseException as error:
        error.machine_observations = {'aggregate_calls':machine.call_count,'aggregate_steps':machine.instruction_steps,'local_calls':machine.call_count-machine.starting_budget['calls'],'local_steps':machine.instruction_steps-machine.starting_budget['instruction_steps'],'instruction_work_exact':True}
        error.failure_evidence = {'profile':profile,'optimization':optimization,'only_case':only_case,'prior_budget':dict(machine.starting_budget),'machine_observations':error.machine_observations,'witness_report':getattr(error,'report',None),'witness_interpreted_calls':getattr(error,'interpreted_calls',None),'witness_interpreted_steps':getattr(error,'interpreted_steps',None),'actual_call_records':machine.case_records,'semantic_control_credit':False,'runtime_DSP_evidence':False}
        raise


def audit(object_bytes,listing,profile,optimization,structural_report,budget):
    machine,structural,modules = construct(object_bytes,listing,profile,optimization,structural_report,budget)
    witness = witness_module()
    result = None
    try:
        result = _run_witness(machine,witness,profile,optimization)
        calls,steps = machine.call_count-budget['calls'],machine.instruction_steps-budget['instruction_steps']
        need(result.get('status') == 'C090_LITERAL_EVENT_WITNESS_PASS' and result.get('interpreted_calls') == calls == 24 and result.get('interpreted_steps') == steps and result.get('successful_frames') == 5 and len(result.get('cases',[])) == 24,'literal witness and actual baseline accounting agree')
        return {'status':'C090_EVENT_SELECTED_SEMANTICS_PASS','profile':profile,'optimization':optimization,'object_sha256':sha(object_bytes),'listing_sha256':sha(listing.encode()),'prior_budget':dict(budget),'interpreted_calls':calls,'interpreted_steps':steps,'successful_frames':5,'aggregate_calls':machine.call_count,'aggregate_steps':machine.instruction_steps,'witness':result,'coverage':_coverage(machine),'selected_functions':list(SELECTED_FUNCTIONS),'selected_function_semantic_admission':True,'all_export_semantic_admission':False,'linked_image_admission':False,'runtime_DSP_evidence':False,'generated_DSP_executions':0}
    except BaseException as error:
        if not hasattr(error,'failure_evidence'):
            error.machine_observations = {'aggregate_calls':machine.call_count,'aggregate_steps':machine.instruction_steps,'local_calls':machine.call_count-budget['calls'],'local_steps':machine.instruction_steps-budget['instruction_steps'],'instruction_work_exact':True}
            error.failure_evidence = {'profile':profile,'optimization':optimization,'prior_budget':dict(budget),'machine_observations':error.machine_observations,'witness_report':getattr(error,'report',result),'actual_call_records':machine.case_records,'semantic_control_credit':False,'runtime_DSP_evidence':False}
        raise


def _discriminator(control,error):
    observed = error.discriminator
    need(type(observed) is dict and observed.get('kind') == control['discriminator_kind'],'control has exact normative discriminator kind')
    if control['discriminator_kind'] == 'first-completion-root':
        expected = 1 if control['label'].startswith('incoming') else 3
        need(observed.get('frame') == 0 and observed.get('field') == 'flags' and observed.get('expected') == expected and observed.get('actual') == (3 if expected == 1 else 1),'canonical opposite completion-root flag')
    elif control['discriminator_kind'] == 'previous-acknowledgement':
        need(type(observed.get('frame')) is int and 0 <= observed['frame'] < 4 and observed.get('field') in ('on','off') and observed.get('actual') == observed.get('current_parameter') and observed.get('actual') != observed.get('expected'),'Latched capture uses current parameter instead of previous acknowledgement')
    else:
        need(observed.get('expected_status') == 4 and observed.get('actual_status') == 0 and observed.get('first_external_write') is not None and observed.get('before_sha256') != observed.get('after_sha256'),'late-invalid index was transactionally accepted with observable stores')


def _save(path,value,cap=2097152):
    raw = json.dumps(value,sort_keys=True,indent=2).encode()+b'\n'
    with path.open('xb') as stream: stream.write(raw[:cap])
    if len(raw) > cap:
        with Path(str(path)+'.overflow.json').open('xb') as stream:
            stream.write((json.dumps({'complete_bytes':len(raw),'complete_sha256':sha(raw),'retained_prefix_bytes':cap,'retained_prefix_sha256':sha(raw[:cap]),'admission':False},sort_keys=True)+'\n').encode())
        raise PrerequisiteError('bounded serialized evidence; adverse prefix retained at '+str(path))


def _read(binding):
    need(type(binding) is dict and set(binding) == {'path','sha256'},'exact absolute path/hash record')
    path = Path(binding['path'])
    need(path.is_absolute(),'absolute evidence path')
    raw = path.read_bytes()
    need(sha(raw) == binding['sha256'],'physical evidence binding '+str(path))
    return raw


def main():
    parser = argparse.ArgumentParser(description='C090 finite query_events/process_events raw-word interpreter; no CPU or DSP execution.')
    parser.add_argument('--inputs',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    freeze_path = P/'docs/development/C090/SOURCE_FREEZE_01.json'
    freeze_raw = freeze_path.read_bytes();freeze = json.loads(freeze_raw)
    own_path = Path(__file__).resolve()
    required = {str(own_path):sha(own_path.read_bytes()),**PINNED,str(WITNESS_PATH):WITNESS_SHA256,str(FACTS_PATH):FACTS_SHA256}
    need(all(freeze['sources'].get(path) == digest and sha(Path(path).read_bytes()) == digest for path,digest in required.items()),'self and all immutable providers/witness/facts authenticated before imports')
    input_raw = args.inputs.read_bytes();input_sha = sha(input_raw)
    need(freeze['sources'].get(str(args.inputs.resolve())) == input_sha,'frozen input manifest')
    need(freeze.get('selected_functions') == list(SELECTED_FUNCTIONS) and freeze.get('budgets') == BUDGETS and all(type(freeze.get('expected_'+key)) is int and freeze['expected_'+key] == wanted for key,wanted in COUNTS.items()),'exact frozen finite counts, selected exports and budgets')
    value = json.loads(input_raw)
    need(value.get('schema') == 'C090-inputs-v1' and value.get('status') == 'C090_SEMANTIC_INPUTS_READY','semantic input schema')
    expected_roles = set(EVENT_FRAMES)
    rows = value['event_objects']
    need(len(rows) == 6 and all(type(row['optimization']) is int for row in rows) and {(row['profile'],row['optimization']) for row in rows} == expected_roles,'six exact canonical event-object roles')
    reports = {(row['profile'],row['optimization']):row['report'] for row in value['structural_reports']}
    need(len(value['structural_reports']) == len(reports) == 6 and set(reports) == expected_roles,'six retained structural prerequisites')
    canonical = {row['profile']:row['source'] for row in value['canonical_sources']}
    need(set(canonical) == set(PROFILE_LAYOUTS) and len(value['canonical_sources']) == 3,'three exact canonical sources')
    for source in canonical.values(): _read(source)
    facts = json.loads(_read({'path':str(FACTS_PATH),'sha256':FACTS_SHA256}))
    need(facts.get('status') == 'C090_PHYSICAL_CONTEXT_SOURCE_FACTS' and facts['input_record']['sha256'] == input_sha,'independent physical context facts bind current input')
    facts_by_role = {(row['profile'],row['optimization']):row for row in facts['roles']}
    need(set(facts_by_role) == expected_roles,'six independent physical context roles')
    for row in rows:
        role = row['profile'],row['optimization'];fact = facts_by_role[role]
        need(fact['bindings']['object']['path'] == row['object']['path'] and fact['bindings']['object']['sha256'] == row['object']['sha256'] and fact['bindings']['listing']['path'] == row['listing']['path'] and fact['bindings']['listing']['sha256'] == row['listing']['sha256'] and fact['structural_report']['path'] == reports[role]['path'] and fact['structural_report']['sha256'] == reports[role]['sha256'] and fact['canonical_source'] == canonical[role[0]],'source/facts/canonical role and structural prerequisite joins')
        depth,offset = EVENT_FRAMES[role];fields = fact['event_function']['fields'];layout = PROFILE_LAYOUTS[role[0]]
        need(fact['event_function']['frame']['maximum_depth_bytes'] == depth and fields['context']['live_rsp_offset'] == offset and fields['context']['bytes'] == layout['context_bytes'] and fields['capture_report']['live_rsp_offset'] == offset+layout['private_report_offset'] and fields['saved_mxcsr']['live_rsp_offset'] == offset+layout['saved_mode_offset'] and fields['working_mxcsr']['live_rsp_offset'] == offset+layout['mode_offset'],'owned context table equals independent physical facts')
    args.output.mkdir(parents=True,exist_ok=False)
    positive,negative = [],[]
    active_machine,last_observed,active_role,active_evidence = None,None,None,None
    budget = {'calls':0,'instruction_steps':0}
    witness = witness_module()
    try:
        for row in rows:
            profile,optimization = row['profile'],row['optimization'];stem=profile+'-O'+str(optimization)
            active_role,active_evidence = {'phase':'baseline','profile':profile,'optimization':optimization,'stem':stem},None
            raw_roles = {key:_read(row[key]) for key in ('object','ir','details','listing','compile_result','details_result','disassembly_result')}
            report = json.loads(_read(reports[profile,optimization]))
            active_machine = None
            result = audit(raw_roles['object'],raw_roles['listing'].decode(),profile,optimization,report,budget)
            active_evidence = result
            last_observed = {'aggregate_calls':result['aggregate_calls'],'aggregate_steps':result['aggregate_steps'],'instruction_work_exact':True}
            need(result['witness']['source_sha256'] == canonical[profile]['sha256'],'independent semantic witness canonical source identity')
            _save(args.output/(stem+'-positive.json'),result)
            positive.append(result)
            budget = {'calls':result['aggregate_calls'],'instruction_steps':result['aggregate_steps']}
        for row in rows:
            profile,optimization = row['profile'],row['optimization'];stem=profile+'-O'+str(optimization)
            original = _read(row['object']);listing = _read(row['listing']).decode()
            for control in mutations(original,listing,profile,optimization):
                name = stem+'-'+control['label']
                active_machine,active_role,active_evidence = None,{'phase':'control','profile':profile,'optimization':optimization,'stem':name,'case_label':control['case_id']},None
                with (args.output/(name+'.obj')).open('xb') as stream: stream.write(control['object'])
                with (args.output/(name+'.listing.txt')).open('x',encoding='utf-8',newline='\n') as stream: stream.write(control['listing_override'])
                structural,modules,prefix,storage = providers()
                structural_report = structural.audit(control['object'],control['listing_override'],profile,optimization)
                _save(args.output/(name+'-structural.json'),structural_report)
                active_machine = None
                machine,structural,modules = construct(control['object'],control['listing_override'],profile,optimization,structural_report,budget)
                active_machine = machine
                diagnostic = {key:value for key,value in control.items() if key not in ('object','listing_override')}
                diagnostic.update({'profile':profile,'optimization':optimization,'object_sha256':sha(control['object']),'listing_sha256':sha(control['listing_override'].encode()),'structural_prerequisite_passed':True,'prior_budget':dict(budget),'generated_DSP_executions':0})
                try: _run_witness(machine,witness,profile,optimization,only_case=control['case_id'])
                except witness.WitnessMismatch as error:
                    local_calls,local_steps = machine.call_count-budget['calls'],machine.instruction_steps-budget['instruction_steps']
                    diagnostic.update({'outcome':'refused','actual_stage':error.stage,'actual_reason':error.reason,'case_label':error.case_label,'discriminator':error.discriminator,'interpreted_calls':local_calls,'interpreted_steps':local_steps,'aggregate_calls':machine.call_count,'aggregate_steps':machine.instruction_steps,'witness_report':error.report})
                    active_evidence = diagnostic
                    _save(args.output/(name+'.json'),diagnostic,262144)
                    need(error.stage == 'semantic' and error.reason == control['reason'] and error.case_label == control['case_id'] and error.profile == profile and error.interpreted_calls == local_calls == 1 and error.interpreted_steps == local_steps and local_steps > 0,'only exact one-call typed semantic causal refusal receives credit')
                    _discriminator(control,error)
                    negative.append(diagnostic)
                    budget = {'calls':machine.call_count,'instruction_steps':machine.instruction_steps}
                else:
                    diagnostic.update({'outcome':'accepted','aggregate_calls':machine.call_count,'aggregate_steps':machine.instruction_steps})
                    active_evidence = diagnostic
                    _save(args.output/(name+'.json'),diagnostic,262144)
                    raise PrerequisiteError('declared semantic control was admitted: '+name)
        baseline_calls = sum(row['interpreted_calls'] for row in positive)
        frames = sum(row['successful_frames'] for row in positive)
        probes = sum(row['interpreted_calls'] for row in negative)
        need(len(positive) == 6 and baseline_calls == 144 and frames == 30 and len(negative) == 12 and probes == 12 and budget['calls'] == 156 and 0 < budget['instruction_steps'] <= LIMITS['steps_per_campaign'],'exact combined finite semantic accounting')
        artifacts = {path.relative_to(args.output).as_posix():sha(path.read_bytes()) for path in sorted(args.output.rglob('*')) if path.is_file()}
        receipt = {'status':'C090_EVENT_SELECTED_SEMANTICS_PASS','positive_profiles':6,'baseline_calls':baseline_calls,'baseline_successful_frames':frames,'negative_controls':12,'control_probe_calls':probes,'total_calls':budget['calls'],'aggregate_steps':budget['instruction_steps'],'selected_functions':list(SELECTED_FUNCTIONS),'selected_function_semantic_admission':True,'all_export_semantic_admission':False,'linked_image_admission':False,'runtime_DSP_evidence':False,'generated_DSP_executions':0,'inputs':{'path':str(args.inputs.resolve()),'sha256':input_sha},'source_freeze_sha256':sha(freeze_raw),'engine_sha256':sha(own_path.read_bytes()),'witness_sha256':WITNESS_SHA256,'physical_facts_sha256':FACTS_SHA256,'sources':required,'limits':LIMITS,'control_expectations':CONTROL_EXPECTATIONS,'artifacts':artifacts}
        _save(args.output/'RECEIPT_01.json',receipt)
    except BaseException as error:
        observed = getattr(error,'machine_observations',None)
        if observed is None and active_machine is not None: observed = {'aggregate_calls':active_machine.call_count,'aggregate_steps':active_machine.instruction_steps,'local_calls':active_machine.call_count-active_machine.starting_budget['calls'],'local_steps':active_machine.instruction_steps-active_machine.starting_budget['instruction_steps'],'instruction_work_exact':True}
        if observed is None and active_evidence is not None: observed = {'aggregate_calls':active_evidence['aggregate_calls'],'aggregate_steps':active_evidence['aggregate_steps'],'instruction_work_exact':True}
        previous_observed = last_observed
        evidence = getattr(error,'failure_evidence',None)
        if evidence is None:
            evidence = {'role':active_role,'machine_observations':observed,'witness_report':getattr(error,'report',None),'witness_interpreted_calls':getattr(error,'interpreted_calls',None),'witness_interpreted_steps':getattr(error,'interpreted_steps',None),'actual_call_records':active_machine.case_records if active_machine is not None else [],'active_result_or_diagnostic':active_evidence,'semantic_control_credit':False,'runtime_DSP_evidence':False}
        path = args.output/'FAILED_ROLE_01.json'
        evidence.update({'role':active_role,'exception':type(error).__name__,'reason':str(error),'function':getattr(error,'function',None),'pc':getattr(error,'pc',None),'completed_budget':dict(budget),'unknown_failed_work_is_not_zero':observed is None})
        evidence_error = None
        try: _save(path,evidence,2097152)
        except BaseException as saving_error: evidence_error = {'type':type(saving_error).__name__,'reason':str(saving_error)}
        failure = {'exception':type(error).__name__,'reason':str(error),'function':getattr(error,'function',None),'pc':getattr(error,'pc',None),'role':active_role,'completed_positive_profiles':len(positive),'completed_negative_controls':len(negative),'completed_budget':budget,'failed_machine_work':observed,'previous_completed_machine_work':previous_observed,'failure_witness_interpreted_calls':getattr(error,'interpreted_calls',None),'failure_witness_interpreted_steps':getattr(error,'interpreted_steps',None),'failure_observed_aggregate_calls':getattr(error,'calls',None),'failure_observed_aggregate_instruction_steps':getattr(error,'instruction_steps',None),'unknown_failed_work_is_not_zero':observed is None,'failed_role_evidence':{'path':str(path),'sha256':sha(path.read_bytes())} if path.is_file() else None,'failure_evidence_write_error':evidence_error,'generated_DSP_executions':0}
        try: _save(args.output/'FAILED_01.json',failure)
        except BaseException as saving_error: print('C090 failure record persistence error: '+str(saving_error),file=sys.stderr)
        raise



if __name__ == '__main__':
    main()
