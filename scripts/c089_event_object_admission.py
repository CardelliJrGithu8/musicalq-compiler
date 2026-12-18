import argparse
import hashlib
import importlib.util
import json
import re
import struct
import sys
from collections import Counter
from pathlib import Path

P = Path(__file__).resolve().parents[1]
PRIOR_PATH = P/'scripts/c088_event_object_admission.py'
PRIOR_SHA256 = 'a9d65ad3e8a168fc11dc6c792c3c12f314f51f96da0e9e77a094ed8c21de4713'
BASE_PATH = P/'scripts/c086_event_object_admission.py'
BASE_SHA256 = 'b73e453521fc7237d92f1bcdcd9bb796938b9c0440f22286258ce72e50c2f5f0'
C088_FREEZE = P/'docs/development/C088/SOURCE_FREEZE_01.json'
C088_FREEZE_SHA256 = 'ae2418434b29b6b471cf9a218057c44cfc2fe797110607398315661c1cce501e'
W = Path(r'C:\Users\profe\.codex\worktrees\c35\MusicalQCompiler\scripts')
PROVIDERS = {
    'c037_frame_audit': '0c58d94919e7510b474efb0317edbd6f2669abf4e857e02835adae6a77d189e5',
    'c038_stack_alias_audit': '507fa6510a84e21037484dc00ca6d2b4e829e3e4ab8446ea265cf172630a8fc1',
    'c039_instruction_bindings': '3f25d7341c3a60524a3e42d60b77dcaade53fe38fe447ee52a19d7c2f5d376e7',
    'c040_read_address_audit': 'bb7c7eede28597f5fd4153ff81d845829ab565d46164ea3b8215d0cfe4e6d691',
    'c041_static_query_audit': 'c8404f613a22838f15cc5ba9bbdbfe37e55366af04f0ed74dfa2b8a660d30781',
}
PROFILES = ('incoming','computed','latched')
SELECTED_ROLE = ('latched',3)
NOP15 = bytes.fromhex('6666666666662e0f1f840000000000')
RETAINED_COUNTS = {'positive_profiles':5,'negative_controls':50,'alias_primitives':10,'alias_positive_primitives':6,'alias_negative_primitives':4}
DECODER_EXPECTATIONS = {
    'exact-fifteen-byte-nop': {'expected_outcome':'accepted','raw_hex':'6666666666662e0f1f840000000000'},
    'overlong-sixteen-byte-nop': {'expected_outcome':'refused','stage':'instruction','reason_fragment':'exact 15-byte NOP encoding','raw_hex':'666666666666662e0f1f840000000000'},
    'truncated-fifteen-byte-nop-form': {'expected_outcome':'refused','stage':'instruction','reason_fragment':'exact 15-byte NOP encoding','raw_hex':'6666666666662e0f1f8400000000'},
    'changed-opcode-fifteen-byte-form': {'expected_outcome':'refused','stage':'instruction','reason_fragment':'exact 15-byte NOP encoding','raw_hex':'6666666666662e0f1e840000000000'},
}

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

class PrerequisiteError(RuntimeError):
    pass

class AdmissionError(ValueError):
    def __init__(self, stage, reason, function=None, pc=None):
        self.stage, self.reason, self.function, self.pc = stage, reason, function, pc
        where = '' if function is None else ' [function='+function+', pc='+hex(pc)+']'
        super().__init__('C089 structural admission refused: '+stage+': '+reason+where)

def need(ok, stage, reason):
    if not ok:
        raise AdmissionError(stage,reason)

def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def _prior():
    if sha(PRIOR_PATH.read_bytes()) != PRIOR_SHA256:
        raise PrerequisiteError('immutable C088 alias definition source')
    name = 'c088_event_object_admission'
    module = sys.modules.get(name)
    if module is None:
        spec = importlib.util.spec_from_file_location(name,PRIOR_PATH)
        module = importlib.util.module_from_spec(spec)
        sys.modules[name] = module
        try: spec.loader.exec_module(module)
        except BaseException:
            sys.modules.pop(name,None)
            raise
    if Path(module.__file__).resolve() != PRIOR_PATH.resolve():
        raise PrerequisiteError('immutable C088 normal import origin')
    return module


def _base(): return _prior()._base()
def _modules(): return _prior()._modules()


def dependencies():
    value = _prior().dependencies()
    expected = {str(BASE_PATH):BASE_SHA256,**{str(W/(name+'.py')):digest for name,digest in PROVIDERS.items()}}
    if value != expected: raise PrerequisiteError('complete unchanged C088/C086 provider closure')
    return {str(PRIOR_PATH):PRIOR_SHA256,**value}


def _unchanged_call(function,*args):
    try: return function(*args)
    except (_prior().AdmissionError,_base().AdmissionError) as error:
        raise AdmissionError(error.stage,error.reason,getattr(error,'function',None),getattr(error,'pc',None)) from error


def _coff(raw): return _unchanged_call(_base()._coff,raw)
def _frames(coff,rows,profile,optimization,modules): return _unchanged_call(_base()._frames,coff,rows,profile,optimization,modules)
def _aliases(rows,frames,modules): return _unchanged_call(_prior()._aliases,rows,frames,modules)
def _synthetic_listing(rows): return _base()._synthetic_listing(rows)
def _disp_field(row): return _unchanged_call(_base()._disp_field,row)


def _decoder_type(module):
    class Decoder(_base()._decoder_type(module)):
        def row(self):
            start = self.at
            if self.code[start:start+6] == b'\x66'*6:
                need(self.code[start:start+15] == NOP15,'instruction','exact 15-byte NOP encoding')
                self.at += 15
                return {'offset':start,'size':15,'bytes':NOP15.hex(),'mnemonic':'nop','operands':[]}
            return _unchanged_call(super().row)
    return Decoder


def _decode(coff, listing, modules):
    base = modules['c039_instruction_bindings']
    decoder = _decoder_type(base)(coff['part'](coff['text']['raw'], coff['text']['size']))
    rows = []
    while decoder.at < len(decoder.code):
        try: rows.append(decoder.row())
        except AdmissionError: raise
        except ValueError as error: raise AdmissionError('instruction', str(error)) from error
    need(type(listing) is str and len(listing.encode()) <= 2097152, 'listing', 'bounded listing text')
    shown, section = [], None
    for line in listing.splitlines():
        if line.startswith('Disassembly of section '):
            section = line[len('Disassembly of section '):-1]
        match = re.match(r'^\s*([0-9a-f]+):\s+((?:[0-9a-f]{2}\s+)+)\s*(\S+)(.*)$', line)
        if not match:
            continue
        need(section == '.text', 'listing', 'listing section ownership')
        at, raw, mnemonic = int(match[1], 16), bytes.fromhex(match[2]), match[3]
        text = match[4].split('#', 1)[0].strip()
        if mnemonic.startswith('j'):
            text = text.split('<', 1)[0].strip()
        try: operands = [] if mnemonic == 'nop' or not text else [base.listing_operand(s) for s in text.split(',')]
        except ValueError as error: raise AdmissionError('listing', str(error)) from error
        if mnemonic == 'shl' and len(operands) == 1:
            operands.append({'kind': 'imm', 'value': 1})
        shown.append((at, raw, mnemonic, operands))
    need(len(shown) == len(rows), 'listing', 'complete raw/listing row count')
    for row, (at, raw, mnemonic, operands) in zip(rows, shown):
        need(at == row['offset'] and raw.hex() == row['bytes'] and len(raw) == row['size'], 'listing', 'independent instruction boundary and bytes')
        need(mnemonic == row['mnemonic'] and len(operands) == len(row['operands']), 'listing', 'independent mnemonic and operand count')
        for expected, actual in zip(row['operands'], operands):
            if expected['kind'] in ('imm', 'target'):
                valid = actual['kind'] == 'imm'
                if expected['kind'] == 'target': valid &= actual.get('value') == expected['value']
                else:
                    bits = expected['width']
                    value = actual.get('value', 1 << bits)
                    valid &= -(1 << (bits-1)) <= value < 1 << bits and value & ((1 << bits)-1) == expected['value']
                need(valid, 'listing', 'raw immediate or branch target')
            else:
                need(actual == {k:v for k,v in expected.items() if k != 'access'}, 'listing', 'independent register memory width direction and access')
    return rows

def _admit(object_bytes, listing, profile, optimization, modules):
    need(profile in PROFILES and type(optimization) is int and optimization in (0,3), 'coff', 'closed canonical profile and optimization')
    coff = _coff(object_bytes)
    rows = _decode(coff,listing,modules)
    frames = _frames(coff,rows,profile,optimization,modules)
    try: literals = modules['c041_static_query_audit'].literals(object_bytes,rows,frames)
    except ValueError as error: raise AdmissionError('coff', 'literal relocation binding: '+str(error)) from error
    need(len(literals) == coff['text']['rc'], 'coff', 'all text relocations bind readonly literal loads')
    alias = _aliases(rows,frames,modules)
    report = {'status':'C089_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS','profile':profile,'optimization':optimization,'object_sha256':sha(object_bytes),'listing_sha256':sha(listing.encode()),'text_sha256':sha(coff['part'](coff['text']['raw'],coff['text']['size'])),'text_bytes':coff['text']['size'],'decoded_instruction_rows':len(rows),'instruction_families':dict(sorted(Counter(r['mnemonic'] for r in rows).items())),'functions':frames,'function_count':10,'literal_relocations':list(literals.values()),'tracked_stack_aliases':alias,'raw_instruction_binding':True,'structural_only':True,'interpreted_calls':0,'exercised_instruction_sites':0,'generated_DSP_executions':0,'machine_semantic_admission':False,'linked_image_admission':False,'runtime_DSP_evidence':False,'external_pointer_stack_disjointness_proved':False}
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
        results.append({'label':label,**CONTROL_EXPECTATIONS[label],'object':raw,'listing_override':shown,'listing_origin':'CANONICAL_ORIGINAL_LISTING' if label == 'unsupported-conditional-move' else 'SYNTHETIC_CONTROL_LISTING'})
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


def _bound(binding, sealed=None):
    if not isinstance(binding,dict) or set(binding) != {'path','sha256'}:
        raise PrerequisiteError('exact path/hash binding')
    path = Path(binding['path'])
    if not path.is_absolute() or not re.fullmatch('[0-9a-f]{64}',binding['sha256']):
        raise PrerequisiteError('absolute source binding and SHA256')
    raw = path.read_bytes()
    if sha(raw) != binding['sha256']:
        raise PrerequisiteError('physical retained binding: '+str(path))
    if sealed is not None and sealed.get(str(path)) != {'sha256':sha(raw),'bytes':len(raw)}:
        raise PrerequisiteError('retained artifact joins sealed C088 file row: '+str(path))
    return raw


def _retained(value,freeze):
    binding = value['retained_results']
    raw = _bound(binding)
    if freeze['sources'].get(binding['path']) != binding['sha256']:
        raise PrerequisiteError('frozen retained-results manifest')
    retained = json.loads(raw)
    if retained.get('schema') != 'C089-retained-structural-results-v1' or retained.get('campaign_pass') is not False or retained.get('expected_counts') != RETAINED_COUNTS:
        raise PrerequisiteError('explicit partial-campaign retained count schema')
    sealed = {}
    for root,tree in value['closed_trees'].items():
        for name,row in tree['files'].items():
            path = str(Path(root)/Path(name))
            if path in sealed and sealed[path] != row: raise PrerequisiteError('conflicting sealed retained file')
            sealed[path] = row
    if retained['actual_review'] != value['roles']['c088_actual_review']:
        raise PrerequisiteError('independent C088 partial review role')
    review = _bound(retained['actual_review'],sealed).decode('utf-8')
    if not re.search(r'(?<![A-Z0-9_])C088_ACTUAL_PARTIAL_FAILURE_REVIEWED(?![A-Z0-9_])',review):
        raise PrerequisiteError('independent C088 partial failure review status')
    if retained['auditor'] != {'path':str(PRIOR_PATH),'sha256':PRIOR_SHA256} or retained['source_freeze'] != {'path':str(C088_FREEZE),'sha256':C088_FREEZE_SHA256}:
        raise PrerequisiteError('exact retained C088 auditor and source freeze')
    _bound(retained['auditor'])
    old_freeze = json.loads(_bound(retained['source_freeze'],sealed))
    old_required = {str(PRIOR_PATH):PRIOR_SHA256,str(BASE_PATH):BASE_SHA256,**{str(W/(name+'.py')):digest for name,digest in PROVIDERS.items()}}
    if any(old_freeze['sources'].get(path) != digest for path,digest in old_required.items()):
        raise PrerequisiteError('retained C088 source closure')
    canonical = {(row['profile'],row['optimization']):row for row in value['event_objects']}
    expected_roles = set(canonical)-{SELECTED_ROLE}
    positive,controls,primitives = retained['positive_profiles'],retained['negative_controls'],retained['alias_primitives']
    if len(positive) != 5 or len(controls) != 50 or len(primitives) != 10:
        raise PrerequisiteError('retained artifact list counts')
    artifacts = set()
    def artifact(bound):
        if bound['path'] in artifacts: raise PrerequisiteError('distinct retained artifact bindings')
        artifacts.add(bound['path'])
        return _bound(bound,sealed)
    roles,decoded = set(),0
    for row in positive:
        role = row['profile'],row['optimization']
        if type(row['optimization']) is not int or role not in expected_roles or role in roles:
            raise PrerequisiteError('exact five retained canonical positive roles')
        roles.add(role)
        original = canonical[role]
        if row['object'] != original['object'] or row['listing'] != original['listing']:
            raise PrerequisiteError('retained positive original object/listing roles')
        original_object = _bound(row['object']); _bound(row['listing'])
        if NOP15 in original_object: raise PrerequisiteError('retained positive contains newly admitted exact NOP15')
        report = json.loads(artifact(row['report']))
        if report.get('status') != 'C088_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS' or (report.get('profile'),report.get('optimization')) != role or report.get('object_sha256') != row['object']['sha256'] or report.get('listing_sha256') != row['listing']['sha256']:
            raise PrerequisiteError('retained structural report role/hash/status')
        if report.get('function_count') != 10 or len(report.get('functions',[])) != 10 or report.get('structural_only') is not True or report.get('interpreted_calls') != 0 or report.get('exercised_instruction_sites') != 0 or report.get('generated_DSP_executions') != 0 or report.get('machine_semantic_admission') is not False or report.get('linked_image_admission') is not False or report.get('runtime_DSP_evidence') is not False:
            raise PrerequisiteError('retained structural-only scope')
        count = report.get('decoded_instruction_rows')
        if type(count) is not int or count <= 0: raise PrerequisiteError('retained decoded-row count')
        decoded += count
    if roles != expected_roles or decoded != 4357:
        raise PrerequisiteError('five retained positive roles and independently reviewed raw row total')
    expected_controls = {(profile,optimization,label) for profile,optimization in expected_roles for label in CONTROL_EXPECTATIONS}
    observed_controls = set()
    for row in controls:
        key = row['profile'],row['optimization'],row['label']
        if type(row['optimization']) is not int or key not in expected_controls or key in observed_controls:
            raise PrerequisiteError('exact fifty retained object control roles')
        observed_controls.add(key)
        diagnostic = json.loads(artifact(row['diagnostic']))
        changed = artifact(row['object']); listing = artifact(row['listing'])
        if NOP15 in changed: raise PrerequisiteError('retained control contains newly admitted exact NOP15')
        if row['label'] == 'unsupported-conditional-move' and sha(listing) != canonical[key[:2]]['listing']['sha256']:
            raise PrerequisiteError('retained unsupported-CMOV uses exact canonical original listing')
        expected = CONTROL_EXPECTATIONS[row['label']]
        if (diagnostic.get('profile'),diagnostic.get('optimization'),diagnostic.get('label')) != key or diagnostic.get('refused') is not True or diagnostic.get('actual_stage') != expected['stage'] or diagnostic.get('expected_stage') != expected['stage'] or diagnostic.get('expected_reason_fragment') != expected['reason_fragment'] or expected['reason_fragment'] not in diagnostic.get('reason','') or diagnostic.get('object_sha256') != sha(changed) or diagnostic.get('listing_origin') != 'SYNTHETIC_CONTROL_LISTING' or (row['label'] != 'unsupported-conditional-move' and not listing.startswith(b'SYNTHETIC_CONTROL_LISTING\n')):
            raise PrerequisiteError('retained typed object control causal diagnostic')
    if observed_controls != expected_controls: raise PrerequisiteError('complete retained object control set')
    old_primitives = _prior().PRIMITIVE_EXPECTATIONS
    observed_primitives,accepted = set(),0
    for row in primitives:
        label = row['label']
        if label not in old_primitives or label in observed_primitives: raise PrerequisiteError('exact ten retained alias primitives')
        observed_primitives.add(label)
        diagnostic = json.loads(artifact(row['diagnostic']))
        raw_primitive = artifact(row['raw']); listing = artifact(row['listing'])
        if NOP15 in raw_primitive: raise PrerequisiteError('retained alias primitive contains newly admitted exact NOP15')
        expected = old_primitives[label]
        if raw_primitive.hex() != expected['raw_hex'] or diagnostic.get('label') != label or diagnostic.get('raw_sha256') != sha(raw_primitive) or diagnostic.get('listing_sha256') != sha(listing) or diagnostic.get('outcome') != expected['expected_outcome'] or diagnostic.get('synthetic_primitive') is not True or diagnostic.get('COFF_admission') is not False or diagnostic.get('frame_admission') is not False or diagnostic.get('machine_semantic_admission') is not False or diagnostic.get('generated_DSP_executions') != 0:
            raise PrerequisiteError('retained alias primitive raw/outcome/scope')
        if expected['expected_outcome'] == 'refused':
            if diagnostic.get('actual_stage') != expected['stage'] or expected['reason_fragment'] not in diagnostic.get('reason',''):
                raise PrerequisiteError('retained alias primitive causal diagnostic')
        else: accepted += 1
    if observed_primitives != set(old_primitives) or accepted != 6 or len(artifacts) != 185:
        raise PrerequisiteError('complete retained alias results and distinct completed artifacts')
    audit_root = P/'artifacts/checkpoint-C088-01/audit'
    declared = {str(Path(audit_root.parent)/Path(name)) for name in value['closed_trees'][str(audit_root.parent)]['files'] if name.startswith('audit/') and name != 'audit/FAILED_01.json'}
    if artifacts != declared: raise PrerequisiteError('all and only 185 completed C088 artifacts retained')
    return {**binding,**RETAINED_COUNTS,'campaign_pass':False,'actual_review':retained['actual_review'],'source_freeze':retained['source_freeze'],'decoded_instruction_rows':decoded,'function_ranges':50,'new_NOP15_absent_from_retained_binaries':True,'retained_binary_search_count':65,'unchanged_alias_definition_sha256':PRIOR_SHA256,'replayed':False}


def _decoder_controls(output,answers):
    modules = _modules()
    for label,expectation in DECODER_EXPECTATIONS.items():
        raw = bytes.fromhex(expectation['raw_hex'])
        stem = 'synthetic-decoder-'+label
        with (output/(stem+'.bin')).open('xb') as stream: stream.write(raw)
        shown = 'SYNTHETIC_DECODER_PRIMITIVE_INPUT\nraw_hex '+raw.hex()+'\n'
        with (output/(stem+'.listing.txt')).open('x',encoding='utf-8',newline='\n') as stream: stream.write(shown)
        diagnostic = {'label':label,**expectation,'raw_sha256':sha(raw),'raw_bytes':len(raw),'synthetic_primitive':True,'scope':'raw exact-NOP decoder boundary only','COFF_admission':False,'frame_admission':False,'alias_admission':False,'machine_semantic_admission':False,'generated_DSP_executions':0}
        decoder = _decoder_type(modules['c039_instruction_bindings'])(raw)
        decoded = []
        try:
            while decoder.at < len(raw): decoded.append(decoder.row())
        except AdmissionError as error:
            diagnostic.update({'outcome':'refused','actual_stage':error.stage,'reason':error.reason,'decoded_instruction_rows':len(decoded),'pc':decoder.at})
            _save(output/(stem+'.json'),diagnostic)
            if expectation['expected_outcome'] != 'refused' or error.stage != expectation['stage'] or expectation['reason_fragment'] not in error.reason:
                raise PrerequisiteError('decoder primitive refused at unrelated causal gate: '+label) from error
        else:
            diagnostic.update({'outcome':'accepted','decoded_rows':decoded,'decoded_instruction_rows':len(decoded)})
            _save(output/(stem+'.json'),diagnostic)
            expected = {'offset':0,'size':15,'bytes':NOP15.hex(),'mnemonic':'nop','operands':[]}
            if expectation['expected_outcome'] != 'accepted' or decoded != [expected]:
                raise PrerequisiteError('decoder primitive admitted or decoded unexpectedly: '+label)
        answers.append(diagnostic)
    return answers


def main():
    parser = argparse.ArgumentParser(description='C089 exact 15-byte NOP structural successor; one fresh event object, no execution semantics.')
    parser.add_argument('--inputs',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    freeze_path = P/'docs/development/C089/SOURCE_FREEZE_01.json'
    freeze = json.loads(freeze_path.read_bytes())
    required = {str(Path(__file__).resolve()):sha(Path(__file__).read_bytes()),str(PRIOR_PATH):PRIOR_SHA256,str(BASE_PATH):BASE_SHA256,**{str(W/(n+'.py')):v for n,v in PROVIDERS.items()}}
    if any(freeze['sources'].get(path) != digest or sha(Path(path).read_bytes()) != digest for path,digest in required.items()):
        raise PrerequisiteError('frozen self and complete normal provider identities before imports')
    if freeze['sources'].get(str(args.inputs.resolve())) != sha(args.inputs.read_bytes()): raise PrerequisiteError('frozen input manifest')
    value = json.loads(args.inputs.read_bytes())
    if value.get('schema') != 'C089-inputs-v1': raise PrerequisiteError('input schema')
    rows = value.get('event_objects',[])
    if len(rows) != 6 or any(type(r['optimization']) is not int for r in rows) or {(r['profile'],r['optimization']) for r in rows} != {(p,o) for p in PROFILES for o in (0,3)}:
        raise PrerequisiteError('exact six canonical event roles with one selected fresh role')
    counts = {'expected_negative_controls':10,'expected_decoder_controls':4,'expected_decoder_positive_controls':1,'expected_decoder_negative_controls':3,**{'retained_expected_'+key:value for key,value in RETAINED_COUNTS.items()}}
    if any(type(freeze.get(key)) is not int or freeze[key] != wanted for key,wanted in counts.items()): raise PrerequisiteError('frozen fresh and retained control counts')
    retained = _retained(value,freeze)
    args.output.mkdir(parents=True,exist_ok=False)
    positive,negative,decoder_controls = [],[],[]
    try:
        _decoder_controls(args.output,decoder_controls)
        row = next(r for r in rows if (r['profile'],r['optimization']) == SELECTED_ROLE)
        raw_roles = {key:_bound(row[key]) for key in ('object','listing','ir','details','compile_result','details_result','disassembly_result')}
        profile,optimization = SELECTED_ROLE
        stem = profile+'-O'+str(optimization)
        listing = raw_roles['listing'].decode('utf-8')
        report = audit(raw_roles['object'],listing,profile,optimization)
        _save(args.output/(stem+'-positive.json'),report)
        positive.append(report)
        for control in mutations(raw_roles['object'],listing,profile,optimization):
            name = stem+'-'+control['label']
            with (args.output/(name+'.obj')).open('xb') as stream: stream.write(control['object'])
            with (args.output/(name+'.listing.txt')).open('x',encoding='utf-8',newline='\n') as stream: stream.write(control['listing_override'])
            diagnostic = {'profile':profile,'optimization':optimization,'label':control['label'],'expected_stage':control['stage'],'expected_reason_fragment':control['reason_fragment'],'listing_origin':control['listing_origin'],'object_sha256':sha(control['object'])}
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
        if len(artifact_map) != 43: raise PrerequisiteError('exact 43 fresh artifacts before receipt')
        combined = {**RETAINED_COUNTS,'positive_profiles':6,'negative_controls':60,'structural_only':True}
        retained_summary = {**value['retained_results'],**RETAINED_COUNTS,'campaign_pass':False}
        receipt = {'status':'C089_EVENT_OBJECT_STRUCTURAL_ADMISSION_PASS','positive_profiles':len(positive),'negative_controls':len(negative),'decoder_controls':len(decoder_controls),'decoder_positive_controls':sum(r['outcome']=='accepted' for r in decoder_controls),'decoder_negative_controls':sum(r['outcome']=='refused' for r in decoder_controls),'retained_results':retained_summary,'retained_reuse_proof':retained,'combined_qualification':combined,'selected_role':{'profile':profile,'optimization':optimization},'input_sha256':sha(args.inputs.read_bytes()),'source_freeze_sha256':sha(freeze_path.read_bytes()),'sources':required,'controls':CONTROL_EXPECTATIONS,'decoder_expectations':DECODER_EXPECTATIONS,'artifacts':artifact_map,'decoded_instruction_rows':sum(r['decoded_instruction_rows'] for r in positive),'function_ranges':sum(r['function_count'] for r in positive),'generated_DSP_executions':0,'machine_semantic_admission':False,'linked_image_admission':False,'runtime_DSP_evidence':False}
        _save(args.output/'RECEIPT_01.json',receipt)
    except BaseException as error:
        _save(args.output/'FAILED_01.json',{'exception':type(error).__name__,'reason':str(error),'function':getattr(error,'function',None),'pc':getattr(error,'pc',None),'completed_positives':len(positive),'completed_controls':len(negative),'completed_decoder_controls':len(decoder_controls),'retained_results':retained,'generated_DSP_executions':0})
        raise


if __name__ == '__main__':
    main()
