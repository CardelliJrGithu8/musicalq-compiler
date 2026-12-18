import argparse
import hashlib
import importlib.util
import json
import re
import struct
import sys
from collections import Counter, deque
from pathlib import Path

P = Path(__file__).resolve().parents[1]
BASE_PATH = P/'scripts/c086_event_object_admission.py'
BASE_SHA256 = 'b73e453521fc7237d92f1bcdcd9bb796938b9c0440f22286258ce72e50c2f5f0'
W = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts')

PROVIDERS = {
    'c037_frame_audit': '0c58d94919e7510b474efb0317edbd6f2669abf4e857e02835adae6a77d189e5',
    'c038_stack_alias_audit': '507fa6510a84e21037484dc00ca6d2b4e829e3e4ab8446ea265cf172630a8fc1',
    'c039_instruction_bindings': '3f25d7341c3a60524a3e42d60b77dcaade53fe38fe447ee52a19d7c2f5d376e7',
    'c040_read_address_audit': 'bb7c7eede28597f5fd4153ff81d845829ab565d46164ea3b8215d0cfe4e6d691',
    'c041_static_query_audit': 'c8404f613a22838f15cc5ba9bbdbfe37e55366af04f0ed74dfa2b8a660d30781',
}
FUNCTIONS = ('aud_query', 'aud_prepare', 'aud_reset', 'aud_release', 'aud_set_param',
             'aud_process', 'aud_completion_info_v1', 'aud_completion_read_v1',
             'aud_query_events', 'aud_process_events')
PROFILES = ('incoming', 'computed', 'latched')
NV = ('rbx', 'rbp', 'rsi', 'rdi', 'r12', 'r13', 'r14', 'r15')
TOP = 'ambiguous-entry-stack-origin'
CONTROL_EXPECTATIONS = {
    'unsupported-conditional-move': {'stage': 'instruction', 'reason_fragment': 'closed conditional-move encoding'},
    'listing-byte-lie': {'stage': 'listing', 'reason_fragment': 'independent instruction boundary and bytes'},
    'export-address-alias': {'stage': 'coff', 'reason_fragment': 'ten distinct function definitions'},
    'unwind-allocation': {'stage': 'frame', 'reason_fragment': 'unwind allocation matches raw prolog'},
    'argument-five-crosses-windows': {'stage': 'frame', 'reason_fragment': 'exact read-only event argument slots'},
    'argument-six-widened': {'stage': 'frame', 'reason_fragment': 'exact read-only event argument slots'},
    'caller-argument-store': {'stage': 'frame', 'reason_fragment': 'exact read-only event argument slots'},
    'local-write-crosses-allocation': {'stage': 'frame', 'reason_fragment': 'direct stack access inside live local allocation'},
    'partial-entry-stack-source': {'stage': 'stack_alias', 'reason_fragment': 'no partial tracked pointer read'},
    'indexed-entry-stack-source': {'stage': 'stack_alias', 'reason_fragment': 'one unscaled tracked stack base'},
}

PRIMITIVE_EXPECTATIONS = {
    'local-pop-preserves-pointer-provenance': {'expected_outcome':'refused','stage':'stack_alias','reason_fragment':'no tracked pointer return escape','raw_hex':'504889e04889042458c3'},
    'same-register-xor-clears-pointer': {'expected_outcome':'accepted','raw_hex':'4889e031c0c3'},
    'movzx-overwrites-pointer-destination': {'expected_outcome':'accepted','raw_hex':'4889e00fb6c2c3'},
    'movd-overwrites-pointer-destination': {'expected_outcome':'accepted','raw_hex':'4889e0660f7ec0c3'},
    'three-operand-imul-overwrites-destination': {'expected_outcome':'accepted','raw_hex':'4889e0486bc20cc3'},
    'whole-store-repairs-ambiguous-destination': {'expected_outcome':'accepted','raw_hex':'4883ec104889e085d274044889042448890424488b142431d231c04883c410c3'},
    'dead-partial-overwrite-kills-only-written-tags': {'expected_outcome':'accepted','raw_hex':'4883ec104889e048890424c704240000000031c04883c410c3'},
    'torn-whole-pointer-reload': {'expected_outcome':'refused','stage':'stack_alias','reason_fragment':'whole unambiguous pointer spill reload','raw_hex':'4883ec104889e048890424c7042400000000488b042431c04883c410c3'},
    'surviving-pointer-fragment-read': {'expected_outcome':'refused','stage':'stack_alias','reason_fragment':'whole unambiguous pointer spill reload','raw_hex':'4883ec104889e048890424c70424000000008b44240431c04883c410c3'},
    'ambiguous-merge-reload-without-overwrite': {'expected_outcome':'refused','stage':'stack_alias','reason_fragment':'whole unambiguous pointer spill reload','raw_hex':'4883ec104889e085d2740448890424488b142431d231c04883c410c3'},
}


class PrerequisiteError(RuntimeError):
    pass


class AdmissionError(ValueError):
    def __init__(self, stage, reason, function=None, pc=None):
        self.stage, self.reason, self.function, self.pc = stage, reason, function, pc
        where = '' if function is None else ' [function='+function+', pc='+hex(pc)+']'
        super().__init__('C088 structural admission refused: '+stage+': '+reason+where)


def need(ok, stage, reason):
    if not ok:
        raise AdmissionError(stage,reason)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def _base():
    if sha(BASE_PATH.read_bytes()) != BASE_SHA256:
        raise PrerequisiteError('immutable C086 definition source')
    name = 'c086_event_object_admission'
    module = sys.modules.get(name)
    if module is None:
        spec = importlib.util.spec_from_file_location(name,BASE_PATH)
        module = importlib.util.module_from_spec(spec)
        sys.modules[name] = module
        try:
            spec.loader.exec_module(module)
        except BaseException:
            sys.modules.pop(name,None)
            raise
    if Path(module.__file__).resolve() != BASE_PATH.resolve():
        raise PrerequisiteError('immutable C086 normal import origin')
    return module


def _modules():
    return _base()._providers()


def dependencies():
    value = _base().dependencies()
    if value != {str(W/(name+'.py')):expected for name,expected in PROVIDERS.items()}:
        raise PrerequisiteError('complete unchanged C086 provider closure')
    return {str(BASE_PATH):BASE_SHA256,**value}


def _coff(raw): return _base()._coff(raw)
def _decode(coff,listing,modules): return _base()._decode(coff,listing,modules)
def _frames(coff,rows,profile,optimization,modules): return _base()._frames(coff,rows,profile,optimization,modules)
def _decoder_type(module): return _base()._decoder_type(module)
def _synthetic_listing(rows): return _base()._synthetic_listing(rows)
def _disp_field(row): return _base()._disp_field(row)
def _slot(name,address,width,access): return _base()._slot(name,address,width,access)


def _aliases(rows, frames, modules):
    aliases = modules['c040_read_address_audit'].ALIASES
    names = modules['c040_read_address_audit'].NAMES
    def regname(operand):
        return names[aliases[operand['name']][0]] if operand['kind'] == 'reg' and operand['name'] in aliases else None
    counts = Counter()
    for frame in frames:
        body = {r['offset']:r for r in rows if frame['begin'] <= r['offset'] < frame['end']}
        registers = dict.fromkeys(names)
        registers['rsp'] = 0
        queue = deque([(frame['begin'], (0,0,registers,{}))])
        incoming, visits = {}, 0
        pc = frame['begin']
        try:
            while queue:
                pc, (depth,local,regs,memory) = queue.popleft()
                need(pc in body, 'stack_alias', 'owned alias CFG boundary')
                if pc in incoming:
                    old = incoming[pc]
                    need(old[:2] == (depth,local), 'stack_alias', 'exact alias frame at merge')
                    merge = lambda a,b: a if a == b else TOP if a is not None or b is not None else None
                    regs = {r:merge(old[2][r],regs[r]) for r in names}
                    memory = {k:merge(old[3].get(k),memory.get(k)) for k in old[3].keys() | memory.keys()}
                    memory = {k:v for k,v in memory.items() if v is not None}
                    if regs == old[2] and memory == old[3]: continue
                incoming[pc] = (depth,local,dict(regs),dict(memory))
                regs, memory = dict(regs), dict(memory)
                visits += 1
                need(visits <= len(body)*32, 'stack_alias', 'bounded alias fixed point')
                row = body[pc]
                m, args = row['mnemonic'], row['operands']
                def rvalue(operand):
                    full = regname(operand)
                    value = regs[full] if full else None
                    need(value is None or operand['width'] == 64, 'stack_alias', 'no partial tracked pointer read')
                    return value
                def address(operand, forming=False):
                    if operand['kind'] != 'mem': return None
                    terms = [regs.get(operand[key]) for key in ('base','index')]
                    need(TOP not in terms, 'stack_alias', 'no ambiguous tracked memory address')
                    if all(v is None for v in terms): return None
                    need(type(terms[0]) is int and operand['index'] is None, 'stack_alias', 'one unscaled tracked stack base')
                    value = terms[0]+operand['displacement']
                    width = operand['width']//8
                    if forming:
                        need(local > 0 and -depth <= value <= -depth+local, 'stack_alias', 'tracked local address formation')
                    elif value >= 0 or value+width > 0:
                        need(_slot(frame['name'], value, width, operand['access']), 'stack_alias', 'exact read-only event argument slots')
                    else:
                        need(local > 0 and -depth <= value and value+width <= -depth+local, 'stack_alias', 'tracked stack access inside live local allocation')
                    counts['tracked_address_checks'] += 1
                    return value
                def load(operand):
                    if operand['kind'] != 'mem': return rvalue(operand)
                    location = address(operand)
                    if location is None: return None
                    width = operand['width']//8
                    tags = [memory.get(location+i) for i in range(width)]
                    if not any(v is not None for v in tags): return None
                    need(width == 8 and all(type(v) is tuple for v in tags), 'stack_alias', 'whole unambiguous pointer spill reload')
                    value = tags[0][0]
                    need(all(tag == (value,i) for i,tag in enumerate(tags)), 'stack_alias', 'contiguous pointer spill provenance')
                    return value
                def store(operand, value):
                    if operand['kind'] == 'reg':
                        full = regname(operand)
                        if full:
                            need(value is None or type(value) is int and operand['width'] == 64, 'stack_alias', 'full unambiguous tracked register write')
                            need(operand['width'] >= 32 or regs[full] is None, 'stack_alias', 'no partial tracked pointer clobber')
                            regs[full] = value
                        return
                    location = address(operand)
                    width = operand['width']//8
                    if value is not None:
                        need(location is not None and width == 8 and type(value) is int, 'stack_alias', 'no tracked pointer escape')
                    if location is None: return
                    for i in range(width):
                        if value is None: memory.pop(location+i,None)
                        else: memory[location+i] = (value,i)
                if m == 'push':
                    need(rvalue(args[0]) is None, 'stack_alias', 'no tracked pointer in save slot')
                    depth += 8
                    regs['rsp'] = -depth
                    if args[0]['name'] == 'rax': local = 8
                elif m == 'pop':
                    value = load({'kind':'mem','base':'rsp','index':None,'scale':1,'displacement':0,'width':64,'access':'read'}) if local == 8 else None
                    store(args[0], value)
                    for key in range(-depth,-depth+8): memory.pop(key,None)
                    depth -= 8
                    regs['rsp'] = -depth
                    if local == 8: local = 0
                elif args and args[0].get('name') == 'rsp' and m in ('add','sub'):
                    amount = args[1]['value']
                    if m == 'sub': depth += amount; local = amount
                    else:
                        for key in range(-depth,-depth+local): memory.pop(key,None)
                        depth -= amount
                        local = 0
                    regs['rsp'] = -depth
                elif m == 'lea': store(args[0],address(args[1],True))
                elif m in ('mov','movabs'): store(args[0],load(args[1]))
                elif m in ('add','sub'):
                    values = [load(o) for o in args]
                    if any(v is not None for v in values):
                        need(type(values[0]) is int and values[1] is None and args[0]['kind'] == 'reg' and args[0]['width'] == 64 and args[1]['kind'] == 'imm', 'stack_alias', 'constant full-width tracked pointer adjustment')
                        value = args[1]['value']
                        if value >= 1 << 63: value -= 1 << 64
                        store(args[0],values[0]+(value if m == 'add' else -value))
                    else: store(args[0],None)
                elif m == 'movzx':
                    need(load(args[1]) is None, 'stack_alias', 'no tracked pointer narrowing through MOVZX')
                    store(args[0],None)
                elif m in ('movd','movss','movaps','movups'):
                    need(load(args[1]) is None, 'stack_alias', 'SIMD transport excludes pointer spill provenance')
                    store(args[0],None)
                elif m == 'imul':
                    need(len(args) == 3 and args[0]['kind'] == 'reg' and args[0]['width'] == 64 and args[2]['kind'] == 'imm' and args[2]['value'] == 12, 'stack_alias', 'closed three-operand multiply transfer')
                    need(load(args[1]) is None, 'stack_alias', 'no tracked pointer multiplication')
                    store(args[0],None)
                elif m in ('cmp','test'):
                    for operand in args:
                        if operand['kind'] == 'mem': address(operand)
                elif m.startswith('j') or m in ('nop','ret'): pass
                elif m in ('stmxcsr','ldmxcsr'):
                    need(load(args[0]) is None, 'stack_alias', 'MXCSR excludes pointer spill')
                elif m in ('xor','xorps') and len(args) == 2 and args[0] == args[1] and args[0]['kind'] == 'reg' and args[0]['width'] >= 32:
                    store(args[0],None)
                else:
                    values = [load(o) for o in args]
                    need(all(v is None for v in values), 'stack_alias', 'no conditional partial or unsupported tracked pointer transformation')
                    if args: store(args[0],None)
                if m == 'ret':
                    need(regs['rax'] is None, 'stack_alias', 'no tracked pointer return escape')
                    continue
                after = (depth,local,regs,memory)
                if m.startswith('j'):
                    queue.append((args[0]['value'],after))
                    if m == 'jmp': continue
                queue.append((pc+row['size'],after))
        except AdmissionError as error:
            raise AdmissionError(error.stage,error.reason,frame['name'],pc) from error
        counts['fixed_point_visits'] += visits
    return dict(counts)

def _admit(object_bytes, listing, profile, optimization, modules):
    need(profile in PROFILES and type(optimization) is int and optimization in (0,3), 'coff', 'closed canonical profile and optimization')
    coff = _coff(object_bytes)
    rows = _decode(coff,listing,modules)
    frames = _frames(coff,rows,profile,optimization,modules)
    try: literals = modules['c041_static_query_audit'].literals(object_bytes,rows,frames)
    except ValueError as error: raise AdmissionError('coff', 'literal relocation binding: '+str(error)) from error
    need(len(literals) == coff['text']['rc'], 'coff', 'all text relocations bind readonly literal loads')
    alias = _aliases(rows,frames,modules)
    report = {'status':'C088_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS','profile':profile,'optimization':optimization,'object_sha256':sha(object_bytes),'listing_sha256':sha(listing.encode()),'text_sha256':sha(coff['part'](coff['text']['raw'],coff['text']['size'])),'text_bytes':coff['text']['size'],'decoded_instruction_rows':len(rows),'instruction_families':dict(sorted(Counter(r['mnemonic'] for r in rows).items())),'functions':frames,'function_count':10,'literal_relocations':list(literals.values()),'tracked_stack_aliases':alias,'raw_instruction_binding':True,'structural_only':True,'interpreted_calls':0,'exercised_instruction_sites':0,'generated_DSP_executions':0,'machine_semantic_admission':False,'linked_image_admission':False,'runtime_DSP_evidence':False,'external_pointer_stack_disjointness_proved':False}
    return report, coff, rows

def audit(object_bytes, listing, profile, optimization):
    try:
        return _admit(object_bytes,listing,profile,optimization,_modules())[0]
    except _base().AdmissionError as error:
        raise AdmissionError(error.stage,error.reason) from error


def mutations(object_bytes, listing, profile, optimization):
    modules = _modules()
    report, coff, rows = _admit(object_bytes,listing,profile,optimization,modules)
    frame = next(f for f in report['functions'] if f['name'] == 'aud_process_events')
    body = [r for r in rows if frame['begin'] <= r['offset'] < frame['end']]
    cmov = [r for r in body if r['mnemonic'] in ('cmovb','cmovae')]
    arg = [r for r in body if r['mnemonic'] == 'mov' and len(r['operands']) == 2 and r['operands'][1]['kind'] == 'mem' and r['operands'][1]['base'] == 'rsp' and r['operands'][1]['displacement'] == frame['maximum_depth_bytes']+40]
    stores = [r for r in body if r['mnemonic'] in ('mov','movss') and r['operands'][0]['kind'] == 'mem' and r['operands'][0]['base'] == 'rsp' and r['operands'][0]['width'] == 32 and r['operands'][0]['displacement'] > 0]
    if len(cmov) != 1 or len(arg) != 1 or not stores: raise PrerequisiteError('unique frozen control anchors')
    results = []
    def add(label, patches, binding_only=False):
        changed = bytearray(object_bytes)
        for at, raw in patches: changed[at:at+len(raw)] = raw
        raw = bytes(changed)
        if label == 'unsupported-conditional-move': shown = listing
        elif binding_only:
            lines = listing.splitlines()
            for i,line in enumerate(lines):
                match = re.match(r'^(\s*[0-9a-f]+:\s+)([0-9a-f]{2})(.*)$',line)
                if match:
                    lines[i] = match[1]+('51' if match[2] != '51' else '50')+match[3]
                    break
            shown = 'SYNTHETIC_CONTROL_LISTING\n'+'\n'.join(lines)+'\n'
        else:
            code = raw[coff['text']['raw']:coff['text']['raw']+coff['text']['size']]
            decoder = _decoder_type(modules['c039_instruction_bindings'])(code)
            decoded = []
            while decoder.at < len(code): decoded.append(decoder.row())
            shown = _synthetic_listing(decoded)
        results.append({'label':label,**CONTROL_EXPECTATIONS[label],'object':raw,'listing_override':shown,'listing_origin':'SYNTHETIC_CONTROL_LISTING'})
    row = cmov[0]
    raw = bytes.fromhex(row['bytes'])
    second = raw.index(15)+1
    add('unsupported-conditional-move',[(coff['text']['raw']+row['offset']+second,b'\x4c')])
    add('listing-byte-lie',[],True)
    function_values = list(coff['functions'])
    symbol = coff['symbols'][coff['functions'][function_values[1]]]
    add('export-address-alias',[(symbol+8,struct.pack('<I',function_values[0]))])
    x = frame['unwind_file_offset']
    data = object_bytes
    count, i = data[x+2], 0
    alloc_patch = None
    while i < count:
        at = x+4+2*i
        op, info = data[at+1] & 15, data[at+1] >> 4
        if op == 1:
            alloc_patch = (at+2,struct.pack('<H',int.from_bytes(data[at+2:at+4],'little')+1))
            break
        if op == 2:
            alloc_patch = (at+1,bytes([((info+1)<<4)|2]))
            break
        i += 1
    if alloc_patch is None: raise PrerequisiteError('control unwind allocation anchor')
    add('unwind-allocation',[alloc_patch])
    row = arg[0]
    field, size = _disp_field(row)
    for label, offset in (('argument-five-crosses-windows',44),('argument-six-widened',48)):
        add(label,[(coff['text']['raw']+row['offset']+field,(frame['maximum_depth_bytes']+offset).to_bytes(size,'little',signed=True))])
    raw = bytes.fromhex(row['bytes'])
    op = 1 if 0x40 <= raw[0] <= 0x4f else 0
    if raw[op] != 0x8b: raise PrerequisiteError('control argument MOV read anchor')
    add('caller-argument-store',[(coff['text']['raw']+row['offset']+op,b'\x89')])
    row = stores[-1]
    field, size = _disp_field(row)
    displacement = frame['allocation_bytes']-2
    if not -(1 << (size*8-1)) <= displacement < 1 << (size*8-1): raise PrerequisiteError('same-extent local control displacement representation')
    add('local-write-crosses-allocation',[(coff['text']['raw']+row['offset']+field,displacement.to_bytes(size,'little',signed=True))])
    query = next(f for f in report['functions'] if f['name'] == 'aud_query')
    expected, changed = ('4989ca','4189e2') if optimization == 0 else ('89ca','89e2')
    selected = [r for r in rows if query['begin'] <= r['offset'] < query['end'] and r['bytes'] == expected]
    if len(selected) != 1: raise PrerequisiteError('exact compound partial-width entry-stack source anchor')
    anchor = selected[0]['offset']
    add('partial-entry-stack-source',[(coff['text']['raw']+anchor,bytes.fromhex(changed))])
    patterns = ((1,'4989ca','4889e0'),(4,'4c891424','8b140890')) if optimization == 0 else ((0,'b801000000','4989e29090'),(19,'89ca83e203','418b140a90'))
    patches = []
    for offset, expected, changed in patterns:
        at = coff['text']['raw']+query['begin']+offset
        old, new = bytes.fromhex(expected), bytes.fromhex(changed)
        if len(old) != len(new) or query['begin']+offset+len(old) > query['end'] or object_bytes[at:at+len(old)] != old: raise PrerequisiteError('exact compound indexed entry-stack source anchors')
        patches.append((at,new))
    add('indexed-entry-stack-source',patches)
    if {r['label'] for r in results} != set(CONTROL_EXPECTATIONS): raise PrerequisiteError('complete declared control selection')
    return results

def _save(path, value):
    raw = json.dumps(value,sort_keys=True,indent=2).encode()+b'\n'
    with path.open('xb') as stream: stream.write(raw)

def _primitive_controls(output, answers):
    modules = _modules()
    for label, expectation in PRIMITIVE_EXPECTATIONS.items():
        raw = bytes.fromhex(expectation['raw_hex'])
        stem = 'synthetic-'+label
        with (output/(stem+'.bin')).open('xb') as stream: stream.write(raw)
        decoder = _decoder_type(modules['c039_instruction_bindings'])(raw)
        rows = []
        while decoder.at < len(raw): rows.append(decoder.row())
        listing = _synthetic_listing(rows).replace('SYNTHETIC_CONTROL_LISTING','SYNTHETIC_ALIAS_PRIMITIVE_LISTING',1)
        with (output/(stem+'.listing.txt')).open('x',encoding='utf-8',newline='\n') as stream: stream.write(listing)
        diagnostic = {'label':label,**expectation,'raw_sha256':sha(raw),'listing_sha256':sha(listing.encode()),'decoded_instruction_rows':len(rows),'synthetic_primitive':True,'scope':'raw decoder and alias regression only','COFF_admission':False,'frame_admission':False,'machine_semantic_admission':False,'generated_DSP_executions':0}
        try:
            result = _aliases(rows,[{'name':'synthetic_'+label.replace('-','_'),'begin':0,'end':len(raw)}],modules)
        except AdmissionError as error:
            diagnostic.update({'outcome':'refused','actual_stage':error.stage,'reason':error.reason,'function':error.function,'pc':error.pc})
            _save(output/(stem+'.json'),diagnostic)
            if expectation['expected_outcome'] != 'refused' or error.stage != expectation['stage'] or expectation['reason_fragment'] not in error.reason:
                raise PrerequisiteError('synthetic primitive failed at unrelated causal gate: '+label) from error
        else:
            diagnostic.update({'outcome':'accepted','tracked_stack_aliases':result})
            _save(output/(stem+'.json'),diagnostic)
            if expectation['expected_outcome'] != 'accepted':
                raise PrerequisiteError('synthetic negative primitive was admitted: '+label)
        answers.append(diagnostic)
    return answers


def main():
    parser = argparse.ArgumentParser(description='C088 corrected structural alias transfer; no execution semantics.')
    parser.add_argument('--inputs',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    freeze_path = P/'docs/development/C088/SOURCE_FREEZE_01.json'
    freeze = json.loads(freeze_path.read_bytes())
    required = {str(Path(__file__).resolve()):sha(Path(__file__).read_bytes()),str(BASE_PATH):BASE_SHA256,**{str(W/(n+'.py')):v for n,v in PROVIDERS.items()}}
    if any(freeze['sources'].get(path) != digest for path,digest in required.items()): raise PrerequisiteError('frozen self and complete provider identity before imports')
    if freeze['sources'].get(str(args.inputs.resolve())) != sha(args.inputs.read_bytes()): raise PrerequisiteError('frozen input manifest')
    value = json.loads(args.inputs.read_bytes())
    if value.get('schema') != 'C088-inputs-v1': raise PrerequisiteError('input schema')
    rows = value.get('event_objects',[])
    if len(rows) != 6 or {(r['profile'],r['optimization']) for r in rows} != {(p,o) for p in PROFILES for o in (0,3)}: raise PrerequisiteError('exact six canonical event roles')
    if freeze.get('expected_negative_controls') != 6*len(CONTROL_EXPECTATIONS): raise PrerequisiteError('frozen negative count')
    if any(type(freeze.get(key)) is not int or freeze[key] != wanted for key,wanted in (('expected_primitive_controls',10),('expected_primitive_positive_controls',6),('expected_primitive_negative_controls',4))): raise PrerequisiteError('frozen synthetic primitive counts')
    args.output.mkdir(parents=True,exist_ok=False)
    positive, negative, primitive = [], [], []
    try:
        _primitive_controls(args.output,primitive)
        for row in rows:
            raw_roles = {}
            for key in ('object','listing','ir','details','compile_result','details_result','disassembly_result'):
                binding = row[key]
                raw = Path(binding['path']).read_bytes()
                if sha(raw) != binding['sha256']: raise PrerequisiteError('retained input role: '+key)
                raw_roles[key] = raw
            profile, optimization = row['profile'],row['optimization']
            stem = profile+'-O'+str(optimization)
            listing = raw_roles['listing'].decode('utf-8')
            report = audit(raw_roles['object'],listing,profile,optimization)
            _save(args.output/(stem+'-positive.json'),report)
            positive.append(report)
            for control in mutations(raw_roles['object'],listing,profile,optimization):
                name = stem+'-'+control['label']
                (args.output/(name+'.obj')).write_bytes(control['object'])
                (args.output/(name+'.listing.txt')).write_text(control['listing_override'],encoding='utf-8',newline='\n')
                diagnostic = {'profile':profile,'optimization':optimization,'label':control['label'],'expected_stage':control['stage'],'expected_reason_fragment':control['reason_fragment'],'listing_origin':'SYNTHETIC_CONTROL_LISTING','object_sha256':sha(control['object'])}
                try: audit(control['object'],control['listing_override'],profile,optimization)
                except AdmissionError as error:
                    diagnostic.update({'refused':True,'actual_stage':error.stage,'reason':error.reason,'function':error.function,'pc':error.pc})
                    _save(args.output/(name+'.json'),diagnostic)
                    if error.stage != control['stage'] or control['reason_fragment'] not in error.reason: raise PrerequisiteError('control failed at unrelated causal gate: '+name) from error
                else:
                    diagnostic.update({'refused':False})
                    _save(args.output/(name+'.json'),diagnostic)
                    raise PrerequisiteError('control was admitted: '+name)
                negative.append(diagnostic)
        artifact_map = {str(path.relative_to(args.output).as_posix()):sha(path.read_bytes()) for path in sorted(args.output.rglob('*')) if path.is_file()}
        receipt = {'status':'C088_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS','positive_profiles':len(positive),'negative_controls':len(negative),'primitive_controls':len(primitive),'primitive_positive_controls':sum(r['outcome']=='accepted' for r in primitive),'primitive_negative_controls':sum(r['outcome']=='refused' for r in primitive),'input_sha256':sha(args.inputs.read_bytes()),'source_freeze_sha256':sha(freeze_path.read_bytes()),'sources':required,'controls':CONTROL_EXPECTATIONS,'primitive_expectations':PRIMITIVE_EXPECTATIONS,'artifacts':artifact_map,'decoded_instruction_rows':sum(r['decoded_instruction_rows'] for r in positive),'function_ranges':sum(r['function_count'] for r in positive),'generated_DSP_executions':0,'machine_semantic_admission':False,'linked_image_admission':False,'runtime_DSP_evidence':False}
        _save(args.output/'RECEIPT_01.json',receipt)
    except BaseException as error:
        _save(args.output/'FAILED_01.json',{'exception':type(error).__name__,'reason':str(error),'function':getattr(error,'function',None),'pc':getattr(error,'pc',None),'completed_positives':len(positive),'completed_controls':len(negative),'completed_primitive_controls':len(primitive),'generated_DSP_executions':0})
        raise


if __name__ == '__main__':
    main()
