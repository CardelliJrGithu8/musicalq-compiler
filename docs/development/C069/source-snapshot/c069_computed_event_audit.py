"""C069 finite ComputedBody raw-byte admission; no tools or native execution.

The pinned C065 mechanisms supply generic decoder/CFG/frame/virtual storage and
raw instruction semantics, never its Incoming audit or witness. No old module,
class, global or cache is retargeted. Computed literals and obligations are local.
"""
from hashlib import sha256
import importlib
import importlib.util
from pathlib import Path
import sys

ROOT = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
MECHANISMS_PATH = ROOT/'scripts/c065_incoming_event_audit.py'
MECHANISMS_SHA256 = '0ff18d9311fba49bb17830706b95112b571432bf9d831cd0b369d434ddbf9084'
WITNESS_PATH = ROOT/'docs/development/C069/source-snapshot/c069_computed_event_witness.py'
WITNESS_SHA256 = '8c4f3341bc6a46df4b8e3b2feabcdfd5e2db745cd716a5d010b0cca06e88877e'
SOURCE_SHA256 = 'ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9'
ORIGINAL_OBJECT_SHA256 = 'ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5'
ORIGINAL_TEXT_SHA256 = 'c7f704f30fba96c506ecf40260b4696312d71752f092d7748d811ad359bd32f2'
WORKLOAD = 'C068/ComputedBody/Native-Legacy-ordinary-events-raw-nonzero-Bool-v1'
TEXT_SIZE = 3555
FINGERPRINT = 0x00BFE2DB
EXPORTS = ('aud_query','aud_prepare','aud_reset','aud_release','aud_set_param','aud_process',
           'aud_query_events','aud_process_events','aud_completion_info_v1','aud_completion_read_v1')


def need(ok,message):
    if not ok: raise ValueError('C069 Computed machine admission refused: '+message)


class PrerequisiteError(ValueError):
    """Dependency/import failures never earn damaged-code refusal credit."""
    def __init__(self,message):
        super().__init__('C069 Computed machine admission refused: prerequisite: '+message)


class CoverageError(ValueError):
    def __init__(self,diagnostics):
        self.diagnostics=diagnostics
        super().__init__('C069 Computed machine admission refused: every nonpadding decoded instruction '
                         'must be exercised; missing '+str(diagnostics['missing_instruction_count']))


def normal_module(path,wanted):
    """Normal, source-pinned import with explicit origin; no cache replacement."""
    path=Path(path);previous=list(sys.path)
    try:
        need(sys.dont_write_bytecode,'Python -B required for immutable dependencies')
        need(sha256(path.read_bytes()).hexdigest()==wanted,'physical source pin '+str(path))
        name=path.stem
        sys.path.insert(0,str(path.parent))
        if name in sys.modules:
            need(Path(sys.modules[name].__file__).resolve()==path.resolve(),'cached module origin')
        spec=importlib.util.find_spec(name)
        need(spec is not None and spec.origin is not None and Path(spec.origin).resolve()==path.resolve(),
             'normal import lookup origin')
        module=importlib.import_module(name)
        need(Path(module.__file__).resolve()==path.resolve(),'loaded module origin')
        return module
    except PrerequisiteError: raise
    except Exception as error:
        raise PrerequisiteError(type(error).__name__+': '+str(error)) from error
    finally: sys.path[:]=previous


def _mechanisms():
    return normal_module(MECHANISMS_PATH,MECHANISMS_SHA256)


def dependencies():
    try:
        base,numeric,hashes=_mechanisms().dependencies()
        complete={str(MECHANISMS_PATH):MECHANISMS_SHA256,**hashes}
        return base,numeric,complete
    except PrerequisiteError: raise
    except Exception as error:
        raise PrerequisiteError(type(error).__name__+': '+str(error)) from error

def structure(object_bytes,listing):
    need(type(object_bytes) is bytes and type(listing) is str and len(listing)<=1024*1024,
         'bounded immutable object/listing inputs')
    base,numeric,hashes=dependencies()
    sections,text,function_map,relocations=base.coff(object_bytes)
    need(text['size']==TEXT_SIZE,'closed complete Computed executable extent')
    code=object_bytes[text['raw']:text['raw']+text['size']]
    decoder=base.decoder_type(numeric)(code);rows=[]
    while decoder.at<len(code):rows.append(decoder.row())
    need(decoder.at==len(code),'complete sequential raw-byte decoding')
    numeric.prior.bind_listing(rows,listing)
    functions=_mechanisms().frames(object_bytes,sections,text,function_map,relocations,rows,numeric.ALIASES)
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
    machine=_mechanisms().machine_type(base)(rows,functions,numeric.ALIASES)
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
        'finite_event_only':True,'finite_computed_only':True,'finite_raw_word_only':True,'native_execution':False,'runtime_evidence':False,
        'linked_image':False,'full_public_module_authority':False,
        'scope':'finite Computed raw-word/Bool and source trace obligations and complete COFF/listing/CFG/frame ownership',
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
    'event completion reads incoming root instead of computed true':'semantic',
    'ordinary completion reads incoming root instead of computed true':'semantic',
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


# These declarations are frozen before the first producer run. "trace" means
# canonical import or protocol/order observations can refuse a changed object
# whose final public words may coincide for the constant-true Computed graph.
MUTATION_OBLIGATIONS = {
    'ordinary nonzero import uses zero equality':'trace',
    'event nonzero import uses zero equality':'trace',
    'event nonzero import tests only low byte':'trace',
    'event import omits full-word zero extension':'trace',
    'preflight stops after first record':'trace',
    'event offset equal to frames is accepted':'raw-word',
    'descending event guard is reversed':'raw-word',
    'preflight permits third parameter index':'raw-word',
    'event count 4097 is accepted':'trace',
    'application event stride is eight':'raw-word',
    'equal-frame event is skipped':'raw-word',
    'event index is loaded as payload':'raw-word',
    'event cursor skips alternating records':'raw-word',
    'event store targets readonly input':'trace',
    'per-frame on parameter reads off parameter':'raw-word',
    'event completion reads incoming root instead of computed true':'raw-word',
    'ordinary completion reads incoming root instead of computed true':'raw-word',
    'completion reserved word is nonzero':'raw-word',
    'quiet commits false instead of true':'raw-word',
    'completion valid bit is missing':'raw-word',
    'public flags overwrite on parameter':'raw-word',
    'configured mode restored instead of caller mode':'raw-word',
    'report is published before final quiet':'trace',
    'private quiet commit precedes completion capture':'trace',
    'successful zero enters body':'raw-word',
    'output stride skips audio words':'raw-word',
    'frame loop evaluates an extra tick':'raw-word',
    'audio output is negative zero':'raw-word',
    'query advertises 48-byte state instead of 44':'raw-word',
    'event context overlaps bookkeeping':'structure',
    'ordinary small unwind describes wrong allocation':'structure',
    'event large unwind describes wrong allocation':'structure',
    'fifth argument reads unowned shadow slot':'structure',
    'event return enters unknown opcode':'structure',
    'factory text extent is extended':'structure',
}

MUTATION_EXPECTED_REASONS = {
    'ordinary nonzero import uses zero equality':'one full public raw Bool read and canonical private import',
    'event nonzero import uses zero equality':'one full public raw Bool read and canonical private import',
    'event nonzero import tests only low byte':'one full public raw Bool read and canonical private import',
    'event import omits full-word zero extension':'one full public raw Bool read and canonical private import',
    'preflight stops after first record':'whole-list offset/index preflight without payload reads',
    'event offset equal to frames is accepted':'invalid tail offset status',
    'descending event guard is reversed':'four literal frames and seven raw events status',
    'preflight permits third parameter index':'invalid tail parameter status',
    'event count 4097 is accepted':'event count overflow event count rejected before list dereference',
    'application event stride is eight':'each raw payload read once before its tick',
    'equal-frame event is skipped':'each raw payload read once before its tick',
    'event index is loaded as payload':'each raw payload read once before its tick',
    'event cursor skips alternating records':'each raw payload read once before its tick',
    'event store targets readonly input':'active event extent is readonly',
    'per-frame on parameter reads off parameter':'both current raw parameter reads on every tick',
    'event completion reads incoming root instead of computed true':'computed completion flags expected 3 observed 1',
    'ordinary completion reads incoming root instead of computed true':'computed completion flags expected 3 observed 1',
    'completion reserved word is nonzero':'flags/current raw controls/reserved captured exactly',
    'quiet commits false instead of true':'all five independent source DAG words',
    'completion valid bit is missing':'computed completion flags expected 3 observed 2',
    'public flags overwrite on parameter':'exact public event writes then quiet then report publication',
    'configured mode restored instead of caller mode':'complete caller MXCSR restoration',
    'report is published before final quiet':'exact public event writes then quiet then report publication',
    'private quiet commit precedes completion capture':'computed completion capture before quiet commit before audio',
    'successful zero enters body':'exactly requested DAG evaluations',
    'output stride skips audio words':'requested output address reached',
    'frame loop evaluates an extra tick':'exactly requested DAG evaluations',
    'audio output is negative zero':'all five independent source DAG words',
    'query advertises 48-byte state instead of 44':'query complete Computed descriptor exact external write sequence',
    'event context overlaps bookkeeping':'closed complete 48-byte private context inside process frame',
    'ordinary small unwind describes wrong allocation':'exact raw Windows unwind allocation',
    'event large unwind describes wrong allocation':'exact raw Windows unwind allocation',
    'fifth argument reads unowned shadow slot':'direct stack/caller-argument ownership',
    'event return enters unknown opcode':'unsupported opcode',
    'factory text extent is extended':'closed complete Computed executable extent',
}


def mutants(object_bytes,listing):
    """35 same-extent changed COFFs; root retains each freshly decoded listing.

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
    def completion(function=event):
        # Public Bool import and private completion both load [rcx+16]. Bind
        # the latter to its unique immediately preceding v4 positive-zero DAG
        # store rather than treating the repeated load bytes as a unique site.
        row=following(select('c7811400000000000000',function))
        need(row['bytes']=='8b8110000000','private computed completion root follows v4 DAG word')
        return row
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
    alter('event completion reads incoming root instead of computed true',completion(),2,(4).to_bytes(4,'little'))
    alter('ordinary completion reads incoming root instead of computed true',completion(ordinary),2,(4).to_bytes(4,'little'))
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
    capture,commit,output=completion()['offset'],select('f30f108110000000')['offset'],select('f30f108114000000')['offset']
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
    need(len(answer)==len(MUTATION_STAGES)==35 and {label for label,_ in answer}==set(MUTATION_STAGES)
         ==set(MUTATION_OBLIGATIONS)==set(MUTATION_EXPECTED_REASONS),
         'exact reviewed mutation inventory')
    need(len({sha256(data).hexdigest() for _,data in answer})==len(answer),'distinct changed payloads')
    return answer
