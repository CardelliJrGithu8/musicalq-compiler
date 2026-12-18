"""C070 finite event Native PE/object binding; no image is loaded or executed.

Full C069 finite raw-word/event machine admission is required after the cheap
complete image/object checks, before any image is admitted. This module
independently parses original COFF symbol/relocation meaning and linked PE
exports, executable bytes and both runtime/unwind records. No old linked audit
is imported or modified. This is one frozen ComputedBody object, not a general
Windows loader, arbitrary-program verifier, native plan or runtime proof.
"""
from hashlib import sha256
import importlib
import importlib.util
from pathlib import Path
import struct
import sys

ROOT = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
MACHINE_PATH = ROOT / 'docs/development/C069/source-snapshot/c069_computed_event_audit.py'
MACHINE_SHA = 'fa99f870d92b91a00af358d0154b1c7812491a81abe96bb9a02bc8710635ac7f'
OBJECT_SHA = 'ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5'
SOURCE_SHA = 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
ORDER = ('aud_query','aud_prepare','aud_reset','aud_release','aud_set_param','aud_process',
         'aud_query_events','aud_process_events','aud_completion_info_v1','aud_completion_read_v1')
EXPORTS = set(ORDER)
TEXT_SIZE = 3555
FRAMES = {'aud_process':120,'aud_process_events':152}
PROLOGS = {'aud_process':bytes.fromhex('4883ec78'),'aud_process_events':bytes.fromhex('4881ec98000000')}
UNWINDS = {'aud_process':bytes.fromhex('0104010004e20000'),
           'aud_process_events':bytes.fromhex('0107020007011300')}
PUBLIC_LAYOUT = {'bytes':44,'quiet_offset':16,'parameter_offset':20,'report_offset':28,
                 'fingerprint':12575451,'protected_backing_bytes':48}
PRIVATE_CONTEXT = {'bytes':48,'saved_mode_offset':24,'mode_offset':28,'report_offset':32,
                   'ordinary_frame':120,'ordinary_context_offset':64,'event_frame':152,'event_context_offset':96}
CONTROL_COUNT = 34
REFUSAL_PREFIX = 'C070 linked event admission refused: '


def need(ok, message):
    if not ok:
        raise ValueError(REFUSAL_PREFIX+message)


class PrerequisiteError(ValueError):
    """A late machine-proof failure can never count as image-control success."""
    def __init__(self, error):
        super().__init__(REFUSAL_PREFIX+'prerequisite: '+str(error))
        diagnostics = getattr(error,'diagnostics',None)
        if isinstance(diagnostics,dict):
            self.diagnostics = diagnostics


def normal_module(path, wanted):
    """Definition-only normal import; never replace a cache entry or old global."""
    path,previous = Path(path),list(sys.path)
    try:
        need(sys.dont_write_bytecode, 'Python -B required for immutable dependencies')
        need(sha256(path.read_bytes()).hexdigest() == wanted, 'physical source pin '+str(path))
        name = path.stem
        sys.path.insert(0,str(path.parent))
        if name in sys.modules:
            need(Path(sys.modules[name].__file__).resolve() == path.resolve(), 'cached finite module origin')
        spec = importlib.util.find_spec(name)
        need(spec is not None and spec.origin is not None and Path(spec.origin).resolve() == path.resolve(),
             'normal finite module file origin')
        module = importlib.import_module(name)
        need(Path(module.__file__).resolve() == path.resolve(), 'loaded finite module origin')
        return module
    except PrerequisiteError: raise
    except Exception as error:
        raise PrerequisiteError(error) from error
    finally:
        sys.path[:] = previous


def dependencies():
    """Expose the physical source closure without invoking any machine proof."""
    try:
        module = normal_module(MACHINE_PATH,MACHINE_SHA)
        _,_,hashes = module.dependencies()
        need(sha256(module.WITNESS_PATH.read_bytes()).hexdigest() == module.WITNESS_SHA256,
             'physical Computed witness source pin')
        complete = {str(MACHINE_PATH):MACHINE_SHA,**hashes,
                    str(module.WITNESS_PATH):module.WITNESS_SHA256}
        return module,complete
    except PrerequisiteError: raise
    except Exception as error:
        raise PrerequisiteError(error) from error


def machine_admission(obj, listing):
    module = normal_module(MACHINE_PATH,MACHINE_SHA)
    bound = module.audit(obj, listing)
    need(bound['machine_admitted'] is True and bound['finite_event_only'] is True
         and bound['finite_computed_only'] is True and bound['finite_raw_word_only'] is True
         and bound['native_execution'] is False and bound['runtime_evidence'] is False
         and bound['linked_image'] is False and bound['full_public_module_authority'] is False,
         'fresh finite Computed event machine prerequisite without runtime authority')
    need(bound['public_layout'] == PUBLIC_LAYOUT and bound['private_context'] == PRIVATE_CONTEXT,
         'exact Computed44/public48-backing/private48 prerequisite profile')
    need(bound['object_sha256'] == sha256(obj).hexdigest() == OBJECT_SHA
         and bound['source_sha256'] == SOURCE_SHA and bound['literals'] == [],
         'frozen object/source identity after full semantic machine admission')
    return bound


def object_structure(data):
    """Independent complete three-section COFF and ADDR32NB interpretation."""
    need(type(data) is bytes and 140 <= len(data) <= 262144, 'bounded original COFF')
    def part(at, size):
        need(0 <= at <= len(data) and 0 <= size <= len(data)-at, 'COFF owned extent')
        return data[at:at+size]
    def u16(at): return int.from_bytes(part(at,2),'little')
    def u32(at): return int.from_bytes(part(at,4),'little')
    machine,count,stamp,sym,n,optional,flags = struct.unpack('<HHIIIHH',part(0,20))
    need((machine,count,stamp,n,optional,flags) == (0x8664,3,0,14,0,0) and sym >= 140,
         'exact original COFF header')
    part(sym,n*18)
    strings = sym+n*18
    string_size = u32(strings)
    need(string_size >= 4 and strings+string_size == len(data), 'complete COFF strings/EOF')
    def name(raw):
        if raw[:4] == b'\0'*4:
            offset = int.from_bytes(raw[4:],'little')
            need(4 <= offset < string_size, 'COFF long symbol offset')
            raw = part(strings+offset,string_size-offset)
            need(b'\0' in raw, 'COFF long symbol terminator')
        return raw.split(b'\0',1)[0].decode('ascii')
    sections,owned = [],[(0,140),(sym,len(data))]
    for index,expected in enumerate(('.text','.pdata','.xdata')):
        at = 20+40*index
        size,raw,rel,rc = u32(at+16),u32(at+20),u32(at+24),u16(at+32)
        need(part(at,8).split(b'\0',1)[0].decode('ascii') == expected
             and u32(at+8) == u32(at+12) == u32(at+28) == u16(at+34) == 0,
             'closed original section header')
        need(size == (TEXT_SIZE,24,16)[index] and raw >= 140
             and u32(at+36) == (0x60500020 if index == 0 else 0x40300040), 'original section size/permissions')
        part(raw,size); owned.append((raw,raw+size))
        need(rc == (6 if index == 1 else 0), 'only six pdata relocation fields')
        if rc:
            part(rel,10*rc); owned.append((rel,rel+10*rc))
        else:
            need(rel == 0, 'no text/xdata relocation pointer')
        sections.append({'index':index+1,'name':expected,'size':size,'raw':raw,'rel':rel,'rc':rc})
    for i,(a,b) in enumerate(owned):
        for c,d in owned[i+1:]:
            need(b <= c or d <= a, 'nonoverlapping original COFF regions')
    need(all(any(a <= i < b for a,b in owned) or byte == 0 for i,byte in enumerate(data)),
         'inert unowned COFF alignment bytes')
    symbols,functions,statics = {},{},{}
    for i in range(n):
        at = sym+18*i
        record = {'name':name(part(at,8)), 'value':u32(at+8),
                  'section':int.from_bytes(part(at+12,2),'little',signed=True)}
        need(1 <= record['section'] <= 3 and part(at+17,1) == b'\0'
             and record['value'] <= sections[record['section']-1]['size'], 'defined nonauxiliary original symbol')
        storage,ty = part(at+16,1)[0],u16(at+14)
        if storage == 2:
            need(ty == 32 and record['section'] == 1 and record['name'] in EXPORTS
                 and record['name'] not in functions, 'unique defined original function')
            functions[record['name']] = record['value']
        else:
            need(storage == 3 and ty == 0 and record['name'] not in statics, 'closed original runtime symbol')
            statics[record['name']] = (record['section'],record['value'])
        symbols[i] = record
    need(len(functions) == 10 and len(set(functions.values())) == 10
         and tuple(name for name,_ in sorted(functions.items(),key=lambda row:row[1])) == ORDER
         and min(functions.values()) == 0, 'ten exact original function starts/order')
    expected_statics = {'aud_process$end':(1,functions['aud_query_events']),
                        'aud_process_events$end':(1,functions['aud_completion_info_v1']),
                        '.xdata$aud_process':(3,0),'.xdata$aud_process_events':(3,8)}
    need(statics == expected_statics, 'four exact original runtime labels')
    pdata,xdata = sections[1:]
    relocations = {}
    for i in range(6):
        at = pdata['rel']+10*i
        site,target,kind = struct.unpack('<IIH',part(at,10))
        need(site in (0,4,8,12,16,20) and site not in relocations and target in symbols and kind == 3,
             'owned unique original ADDR32NB field')
        symbol = symbols[target]
        value = symbol['value']+u32(pdata['raw']+site)
        need(value <= 0xFFFFFFFF, 'nonwrapping original relocation value')
        relocations[site] = {'section':symbol['section'],'value':value,'symbol':symbol['name'],'type':kind}
    runtime = []
    for index,(function,amount) in enumerate(FRAMES.items()):
        at = index*12
        begin,end,unwind = [relocations[at+field] for field in (0,4,8)]
        next_name = 'aud_query_events' if index == 0 else 'aud_completion_info_v1'
        need((begin['section'],end['section'],unwind['section']) == (1,1,3)
             and (begin['value'],end['value'],unwind['value']) ==
                 (functions[function],functions[next_name],index*8), 'exact original runtime relocation meanings')
        raw = part(xdata['raw']+unwind['value'],8)
        need(raw == UNWINDS[function], 'exact original small/large unwind allocation')
        need(part(sections[0]['raw']+begin['value'],len(PROLOGS[function])) == PROLOGS[function],
             'independent raw prolog/unwind binding')
        need([relocations[at+field]['symbol'] for field in (0,4,8)] ==
             [function,function+'$end','.xdata$'+function], 'exact runtime relocation symbol ownership')
        runtime.append({'name':function,'begin':begin['value'],'end':end['value'],'frame_bytes':amount,
                        'unwind_hex':raw.hex(),'prolog_size':len(PROLOGS[function]),
                        'object_unwind_file_offset':xdata['raw']+unwind['value']})
    return sections[0],functions,runtime,relocations


def audit(image_bytes, object_bytes, listing):
    try:
        return inspect(image_bytes,object_bytes,listing)
    except (ValueError,KeyError,TypeError,IndexError,UnicodeError,struct.error,OSError,ImportError) as error:
        if str(error).startswith(REFUSAL_PREFIX):
            raise
        refusal = ValueError(REFUSAL_PREFIX+'prerequisite: '+str(error))
        diagnostics = getattr(error,'diagnostics',None)
        if isinstance(diagnostics,dict):
            refusal.diagnostics = diagnostics
        raise refusal from error


def inspect(data, obj, listing):
    need(type(data) is bytes and type(obj) is bytes and 512 <= len(data) <= 262144
         and type(listing) is str, 'bounded immutable image/object/listing')
    text,functions,object_runtime,relocations = object_structure(obj)
    def part(at, size):
        need(0 <= at <= len(data) and 0 <= size <= len(data)-at, 'PE raw extent')
        return data[at:at+size]
    def u16(at): return int.from_bytes(part(at,2),'little')
    def u32(at): return int.from_bytes(part(at,4),'little')
    def u64(at): return int.from_bytes(part(at,8),'little')
    need(part(0,2) == b'MZ', 'DOS header')
    pe = u32(60)
    need(pe >= 64 and part(pe,4) == b'PE\0\0', 'PE signature')
    need(u16(pe+4) == 0x8664 and u32(pe+8) == u32(pe+12) == u32(pe+16) == 0
         and u16(pe+22) & 0x2002 == 0x2002, 'deterministic AMD64 executable DLL header')
    count,optional,optional_size = u16(pe+6),pe+24,u16(pe+20)
    need(count == 3 and optional_size == 240 and u16(optional) == 0x20B
         and u32(optional+16) == 0 and u32(optional+108) == 16, 'strict no-entry PE32+')
    part(optional,optional_size)
    sa,fa,image_size,headers = u32(optional+32),u32(optional+36),u32(optional+56),u32(optional+60)
    need(512 <= fa <= 65536 and fa & (fa-1) == 0 and sa >= 4096 and sa & (sa-1) == 0 and sa >= fa,
         'PE power-of-two alignments')
    need(u64(optional+24) > 0 and u64(optional+24) % 65536 == 0 and u16(optional+70) & 0x140 == 0x140,
         'aligned image base/NX/dynamicbase')
    table = optional+optional_size
    need(table+40*count <= headers <= len(data) and headers % fa == 0 and image_size % sa == 0,
         'PE complete header/image extent')
    sections = []
    for i in range(count):
        at = table+40*i
        name = part(at,8).split(b'\0',1)[0].decode('ascii')
        vs,rva,size,raw = struct.unpack('<IIII',part(at+8,16))
        flags = u32(at+36)
        need(name in ('.text','.rdata','.pdata') and name not in [s['name'] for s in sections], 'exact unique image sections')
        need(vs > 0 and size >= vs and rva >= sa and rva % sa == 0 and size % fa == 0
             and raw >= headers and raw % fa == 0 and rva+max(vs,size) <= image_size,
             'bounded backed aligned section')
        part(raw,size)
        need(flags & 0xE0000000 == (0x60000000 if name == '.text' else 0x40000000), 'RX code and RO/NX metadata only')
        sections.append({'name':name,'header_offset':at,'rva':rva,'virtual_size':vs,'raw_size':size,'raw_offset':raw,'flags':flags})
    for ranges in ([(s['raw_offset'],s['raw_offset']+s['raw_size']) for s in sections],
                   [(s['rva'],s['rva']+max(s['virtual_size'],s['raw_size'])) for s in sections]):
        ranges.sort()
        need(all(a[1] <= b[0] for a,b in zip(ranges,ranges[1:])), 'no raw/virtual section overlap')
    need(max(s['raw_offset']+s['raw_size'] for s in sections) == len(data), 'no image overlay')
    maximum = max(s['rva']+max(s['virtual_size'],s['raw_size']) for s in sections)
    need(image_size == (maximum+sa-1)//sa*sa, 'exact aligned image size')
    def mapped(rva, size, executable=None):
        need(type(rva) is int and size > 0 and 0 <= rva and rva+size <= 0x100000000, 'RVA arithmetic')
        found = [s for s in sections if s['rva'] <= rva and rva+size <= s['rva']+s['virtual_size']]
        need(len(found) == 1, 'unique complete raw/virtual RVA backing')
        section = found[0]
        if executable is not None:
            need(bool(section['flags'] & 0x20000000) == executable, 'RVA executable ownership')
        return section['raw_offset']+rva-section['rva'],section
    directories = []
    for i in range(16):
        at = optional+112+8*i
        rva,size = struct.unpack('<II',part(at,8))
        need(bool(rva) == bool(size) and (i in (0,3) or (rva,size) == (0,0)),
             'paired directories; no imports/TLS/relocations/other loader infrastructure')
        directories.append({'index':i,'file_offset':at,'rva':rva,'size':size})
    er,es = directories[0]['rva'],directories[0]['size']
    need(es >= 40, 'export directory present')
    ep,export_section = mapped(er,es,False)
    need(export_section['name'] == '.rdata', 'readonly export directory')
    characteristic,stamp,major,minor,dll_name,base,nf,nn,ft,nt,ot = struct.unpack('<IIHHIIIIIII',part(ep,40))
    need(characteristic == stamp == major == minor == 0 and base == 1 and nf == nn == 10,
         'exact ten-export counts/ordinal base/version')
    def export_owned(rva, size):
        need(er <= rva and rva+size <= er+es, 'export table/string directory ownership')
        return mapped(rva,size,False)[0]
    def string(rva):
        at = export_owned(rva,1)
        end = data.find(b'\0',at,min(ep+es,at+129))
        need(end > at and all(32 <= byte < 127 for byte in part(at,end-at)), 'bounded nonempty ASCII export string')
        export_owned(rva,end-at+1)
        return part(at,end-at).decode('ascii'),at
    dll_string,dll_string_offset = string(dll_name)
    ft_at,nt_at,ot_at = export_owned(ft,40),export_owned(nt,40),export_owned(ot,20)
    exports,names,ordinals = [],[],set()
    for i in range(10):
        name,name_offset = string(u32(nt_at+4*i))
        ordinal = u16(ot_at+2*i)
        need(ordinal < 10 and ordinal not in ordinals, 'all ten ordinals without aliases/holes')
        ordinals.add(ordinal)
        rva = u32(ft_at+4*ordinal)
        need(not er <= rva < er+es, 'no forwarded export')
        file_offset,_ = mapped(rva,1,True)
        exports.append({'name':name,'rva':rva,'file_offset':file_offset,'eat_offset':ft_at+4*ordinal,
                        'name_pointer_offset':nt_at+4*i,'ordinal_offset':ot_at+2*i,
                        'name_file_offset':name_offset,'ordinal':base+ordinal})
        names.append(name)
    need(names == sorted(EXPORTS) and len({e['rva'] for e in exports}) == 10 and ordinals == set(range(10)),
         'exact sorted ten distinct direct exports')
    deltas = {entry['rva']-functions[entry['name']] for entry in exports}
    need(len(deltas) == 1, 'ten exported starts share exact original text placement')
    text_rva = deltas.pop()
    text_section = next(s for s in sections if s['name'] == '.text')
    need(text_rva == text_section['rva'] and text_section['virtual_size'] == text['size'], 'whole executable text is one original object')
    text_file,_ = mapped(text_rva,text['size'],True)
    need(part(text_file,text['size']) == obj[text['raw']:text['raw']+text['size']], 'complete executable bytes equal without fixups')
    padding = part(text_section['raw_offset']+text['size'],text_section['raw_size']-text['size'])
    need(all(byte in (0,0xCC) for byte in padding), 'canonical inert executable alignment padding')
    pr,ps = directories[3]['rva'],directories[3]['size']
    need(ps == 24, 'exact two-entry runtime directory')
    pp,psection = mapped(pr,ps,False)
    need(psection['name'] == '.pdata' and psection['rva'] == pr and psection['virtual_size'] == ps,
         'complete readonly pdata owns both runtimes')
    runtime,previous_end,unwind_ranges = [],0,[]
    for i,source in enumerate(object_runtime):
        at = pp+12*i
        begin,end,unwind = struct.unpack('<III',part(at,12))
        need(previous_end <= begin < end and (begin,end) == (text_rva+source['begin'],text_rva+source['end']),
             'ordered exact ordinary/event runtime ranges')
        previous_end = end
        mapped(begin,end-begin,True)
        raw = bytes.fromhex(source['unwind_hex'])
        need(unwind % 4 == 0, 'aligned runtime unwind')
        up,usection = mapped(unwind,len(raw),False)
        need(usection['name'] == '.rdata' and part(up,len(raw)) == raw, 'exact owned ordinary/event unwind bytes')
        need(all(up+len(raw) <= a or b <= up for a,b in unwind_ranges)
             and (up+len(raw) <= ep or ep+es <= up), 'unwind records distinct from each other and exports')
        unwind_ranges.append((up,up+len(raw)))
        runtime.append({'name':source['name'],'begin_rva':begin,'end_rva':end,'frame_bytes':source['frame_bytes'],
                        'unwind_rva':unwind,'unwind_file_offset':up,'unwind_hex':raw.hex(),'prolog_size':source['prolog_size'],
                        'pdata_file_offset':at,'stack_metadata_bound_to_object':True})
    # Image damage is refused by its actual PE/object obligation before an
    # unchanged finite machine proof is repeated. Every admitted image still
    # requires the full current C069 raw-word/event audit, never a saved report.
    try:
        bound = machine_admission(obj,listing)
        frames = bound['functions']
        need(len(frames) == 10 and {frame['name'] for frame in frames} == EXPORTS, 'ten admitted machine functions')
        ordered = sorted(functions.items(),key=lambda row:row[1])
        for i,(name,begin) in enumerate(ordered):
            end = ordered[i+1][1] if i+1 < len(ordered) else text['size']
            frame = next(frame for frame in frames if frame['name'] == name)
            need((frame['begin'],frame['end'],frame['frame_bytes'],frame['prolog_size']) ==
                 (begin,end,FRAMES.get(name,0),len(PROLOGS.get(name,b''))), 'independent COFF/machine partition and frames')
    except Exception as error:
        raise PrerequisiteError(error) from error
    return {'scope':'finite frozen C068 ComputedBody Native ordinary/event linked image only',
            'image_sha256':sha256(data).hexdigest(),'object_sha256':sha256(obj).hexdigest(),'image_bytes':len(data),
            'pe_offset':pe,'optional_offset':optional,'section_headers':sections,'directory_rows':directories,
            'export_directory_file_offset':ep,'export_directory_rva':er,'export_directory_bytes':es,
            'dll_name':dll_string,'dll_name_file_offset':dll_string_offset,'exports':exports,
            'text_file_offset':text_file,'text_rva':text_rva,'text_bound_bytes':text['size'],'whole_text_bound':True,
            'text_sha256':sha256(part(text_file,text['size'])).hexdigest(),
            'text_fixups':0,'literal_bindings':[],'runtime_functions':runtime,'object_pdata_relocations':relocations,
            'event_machine_admitted':True,'finite_event_only':True,'finite_computed_only':True,'finite_raw_word_only':True,
            'public_layout':PUBLIC_LAYOUT.copy(),'private_context':PRIVATE_CONTEXT.copy(),
            'machine_proof_freshly_invoked':True,'machine_prerequisite_recheck_only':True,
            'additional_numerical_or_host_coverage':False,
            'machine_source_sha256':MACHINE_SHA,'source_sha256':SOURCE_SHA,
            'machine_assertion_count':bound['semantic_witness']['assertion_count'],
            'machine_interpreted_calls':bound['interpreted_calls'],'machine_interpreted_steps':bound['interpreted_steps'],
            'machine_exercised_instruction_sites':bound['exercised_instruction_sites'],'workload':bound['workload'],
            'linked_image':True,'native_execution':False,'runtime_evidence':False,'general_float_domain':False,
            'full_public_module_authority':False,'native_runner_authority':False,'finite_linked_image_only':True}


# Freeze both maps before constructing controls or invoking the positive proof.
# Every image control must refuse at its own cheap image/object check, before
# any C069 prerequisite invocation. A late proof/coverage failure is fatal.
MUTATION_STAGES = {
    'changed-query-code':'image_object',
    'changed-ordinary-body-code':'image_object',
    'changed-event-body-code':'image_object',
    'export-start-aud_completion_info_v1':'image_object',
    'export-start-aud_completion_read_v1':'image_object',
    'export-start-aud_prepare':'image_object',
    'export-start-aud_process':'image_object',
    'export-start-aud_process_events':'image_object',
    'export-start-aud_query':'image_object',
    'export-start-aud_query_events':'image_object',
    'export-start-aud_release':'image_object',
    'export-start-aud_reset':'image_object',
    'export-start-aud_set_param':'image_object',
    'aliased-export':'image_object',
    'forwarded-export':'image_object',
    'eat-outside-export-directory':'image_object',
    'nonzero-entrypoint':'image_object',
    'import-directory':'image_object',
    'tls-directory':'image_object',
    'nx-disabled':'image_object',
    'writable-text':'image_object',
    'executable-metadata':'image_object',
    'unknown-section':'image_object',
    'export-directory-outside-backed-metadata':'image_object',
    'extra-runtime-entry':'image_object',
    'aud_process-runtime-begin':'image_object',
    'aud_process-runtime-end':'image_object',
    'aud_process-unwind-allocation':'image_object',
    'aud_process_events-runtime-begin':'image_object',
    'aud_process_events-runtime-end':'image_object',
    'aud_process_events-unwind-allocation':'image_object',
    'event-unwind-aliases-ordinary':'image_object',
    'noncanonical-executable-padding':'image_object',
    'image-overlay':'image_object',
}

MUTATION_EXPECTED_REASONS = {
    'changed-query-code':'complete executable bytes equal without fixups',
    'changed-ordinary-body-code':'complete executable bytes equal without fixups',
    'changed-event-body-code':'complete executable bytes equal without fixups',
    'export-start-aud_completion_info_v1':'ten exported starts share exact original text placement',
    'export-start-aud_completion_read_v1':'ten exported starts share exact original text placement',
    'export-start-aud_prepare':'ten exported starts share exact original text placement',
    'export-start-aud_process':'ten exported starts share exact original text placement',
    'export-start-aud_process_events':'ten exported starts share exact original text placement',
    'export-start-aud_query':'ten exported starts share exact original text placement',
    'export-start-aud_query_events':'ten exported starts share exact original text placement',
    'export-start-aud_release':'ten exported starts share exact original text placement',
    'export-start-aud_reset':'ten exported starts share exact original text placement',
    'export-start-aud_set_param':'ten exported starts share exact original text placement',
    'aliased-export':'exact sorted ten distinct direct exports',
    'forwarded-export':'no forwarded export',
    'eat-outside-export-directory':'export table/string directory ownership',
    'nonzero-entrypoint':'strict no-entry PE32+',
    'import-directory':'paired directories; no imports/TLS/relocations/other loader infrastructure',
    'tls-directory':'paired directories; no imports/TLS/relocations/other loader infrastructure',
    'nx-disabled':'aligned image base/NX/dynamicbase',
    'writable-text':'RX code and RO/NX metadata only',
    'executable-metadata':'RX code and RO/NX metadata only',
    'unknown-section':'exact unique image sections',
    'export-directory-outside-backed-metadata':'unique complete raw/virtual RVA backing',
    'extra-runtime-entry':'exact two-entry runtime directory',
    'aud_process-runtime-begin':'ordered exact ordinary/event runtime ranges',
    'aud_process-runtime-end':'ordered exact ordinary/event runtime ranges',
    'aud_process-unwind-allocation':'exact owned ordinary/event unwind bytes',
    'aud_process_events-runtime-begin':'ordered exact ordinary/event runtime ranges',
    'aud_process_events-runtime-end':'ordered exact ordinary/event runtime ranges',
    'aud_process_events-unwind-allocation':'exact owned ordinary/event unwind bytes',
    'event-unwind-aliases-ordinary':'exact owned ordinary/event unwind bytes',
    'noncanonical-executable-padding':'canonical inert executable alignment padding',
    'image-overlay':'no image overlay',
}


def mutations(admitted, image):
    """34 finite image controls. A report supplies sites, never admission authority."""
    need(type(image) is bytes and admitted['image_sha256'] == sha256(image).hexdigest(), 'control image/report identity')
    result = []
    def change(label, at, replacement):
        need(0 <= at <= len(image)-len(replacement), 'bounded image control span')
        changed = bytearray(image)
        changed[at:at+len(replacement)] = replacement
        need(bytes(changed) != image, 'actual changed image control')
        result.append((label,bytes(changed)))
    def dword(label, at, value): change(label,at,struct.pack('<I',value))
    def flip(label, at): change(label,at,bytes([image[at]^1]))
    text = next(s for s in admitted['section_headers'] if s['name'] == '.text')
    ro = next(s for s in admitted['section_headers'] if s['name'] == '.rdata')
    exports = admitted['exports']
    ordinary = next(e for e in exports if e['name'] == 'aud_process')
    event = next(e for e in exports if e['name'] == 'aud_process_events')
    # Role-derived rows: ordinary uses signed imm8/four bytes; events imm32/seven.
    for entry in (ordinary,event):
        prolog=PROLOGS[entry['name']];at=entry['file_offset']
        need(image[at:at+len(prolog)] == prolog, 'actual processing prolog control anchor')
        need(image[at+len(prolog):at+len(prolog)+8] == bytes.fromhex('48898c2400000000'),
             'actual processing first-body control anchor')
    flip('changed-query-code',admitted['text_file_offset'])
    flip('changed-ordinary-body-code',ordinary['file_offset']+len(PROLOGS['aud_process']))
    flip('changed-event-body-code',event['file_offset']+len(PROLOGS['aud_process_events']))
    need(len(exports) == 10, 'ten export controls')
    for entry in exports:
        dword('export-start-'+entry['name'],entry['eat_offset'],entry['rva']+1)
    first = exports[0]
    dword('aliased-export',first['eat_offset'],exports[1]['rva'])
    dword('forwarded-export',first['eat_offset'],admitted['export_directory_rva'])
    dword('eat-outside-export-directory',admitted['export_directory_file_offset']+28,
          admitted['export_directory_rva']+admitted['export_directory_bytes']-4)
    optional = admitted['optional_offset']
    dword('nonzero-entrypoint',optional+16,event['rva'])
    change('import-directory',optional+120,struct.pack('<II',ro['rva'],8))
    change('tls-directory',optional+112+9*8,struct.pack('<II',ro['rva'],40))
    flags = struct.unpack_from('<H',image,optional+70)[0]
    change('nx-disabled',optional+70,struct.pack('<H',flags & ~0x100))
    dword('writable-text',text['header_offset']+36,text['flags']|0x80000000)
    dword('executable-metadata',ro['header_offset']+36,ro['flags']|0x20000000)
    change('unknown-section',ro['header_offset'],b'.extra\0\0')
    dword('export-directory-outside-backed-metadata',optional+116,ro['virtual_size']+1)
    exception = next(d for d in admitted['directory_rows'] if d['index'] == 3)
    dword('extra-runtime-entry',exception['file_offset']+4,exception['size']+12)
    runtime = admitted['runtime_functions']
    need([row['name'] for row in runtime] == list(FRAMES), 'both ordinary/event runtime controls')
    for row in runtime:
        dword(row['name']+'-runtime-begin',row['pdata_file_offset'],row['begin_rva']+1)
        dword(row['name']+'-runtime-end',row['pdata_file_offset']+4,row['end_rva']+1)
        if row['name'] == 'aud_process':
            # UWOP_ALLOC_SMALL: change the allocation-info nibble, retaining op2.
            at=row['unwind_file_offset']+5
            need(image[at] == 0xe2, 'ordinary small-allocation control field')
            change(row['name']+'-unwind-allocation',at,bytes([image[at]^0x10]))
        else:
            need(image[row['unwind_file_offset']+6:row['unwind_file_offset']+8] == b'\x13\0',
                 'event large-allocation control field')
            flip(row['name']+'-unwind-allocation',row['unwind_file_offset']+6)
    dword('event-unwind-aliases-ordinary',runtime[1]['pdata_file_offset']+8,runtime[0]['unwind_rva'])
    need(text['raw_size'] > text['virtual_size'], 'actual executable alignment padding control')
    change('noncanonical-executable-padding',text['raw_offset']+text['virtual_size'],b'\x90')
    result.append(('image-overlay',image+b'\0'))
    need(len(result) == CONTROL_COUNT and len({name for name,_ in result}) == CONTROL_COUNT
         and {name for name,_ in result} == set(MUTATION_STAGES) == set(MUTATION_EXPECTED_REASONS)
         and len({payload for _,payload in result}) == CONTROL_COUNT, '34 unique finite image controls')
    return result
