"""Read C034 probe observations using only the frozen independent JSON data."""
from pathlib import Path
from hashlib import sha256
import json

def need(ok, message):
    if not ok: raise RuntimeError('C034_READ_REFUSED: '+message)

def probes(root, golden):
    g=json.loads(Path(golden).read_bytes()); memory=g['memory_contract']
    poison=memory['poison_output_word']; modes=memory['mxcsr_test_words']
    info=g['info_guard_rows']; read=[r for r in g['read_guard_rows'] if r['output'] not in ['state-minus16','state-plus44']]
    expected=[]
    for mode in modes:
        for kind,rows in [(0,info),(1,read),(2,g['transport_rows'])]:
            for index,row in enumerate(rows):
                status=0 if kind==2 else row['status']; words=[poison]*6
                if status==0:
                    selected=g['fixture']['info_words'] if kind==0 else (row['words'] if kind==2 else g['transport_rows'][0]['words'])
                    words[:len(selected)]=selected
                expected.append((kind,index,mode,status,words))
    need(len(expected)==280, 'literal matrix count')
    result={}
    for name in ['native-3','llvm-0','llvm-3']:
        p=Path(root)/('probe-'+name)/'probe.stdout'; raw=p.read_bytes(); lines=raw.decode('ascii').splitlines()
        need(len(lines)==280, name+' complete call count')
        for line,(kind,index,mode,status,words) in zip(lines,expected):
            f=line.split('|'); need(len(f)==15 and f[0]=='C034', 'probe fields')
            need(int(f[1])==kind and int(f[2])==index, name+' exact order/identity')
            values=[int(v) for v in f[3:]]
            need(values==[mode,status,1,1,mode,mode,*words], name+' independent literal row '+str(kind)+':'+str(index))
        audit=(p.parent/'object-audit.txt').read_text().strip()
        result[name]={'calls':280,'stdout_sha256':sha256(raw).hexdigest(),'object_sha256':sha256((p.parent/'query.obj').read_bytes()).hexdigest(),'executable_sha256':sha256((p.parent/'probe.exe').read_bytes()).hexdigest(),'object_audit':audit}
    return {'calls':840,'query_leaf_executables':3,'generator_module_cells':0,'probes':result,'model_only_adjacent_rows':2,'data_only_placement_rows':5}

if __name__=='__main__':
    import sys
    print(json.dumps(probes(Path(sys.argv[1]),Path(sys.argv[2])),sort_keys=True,indent=2))
