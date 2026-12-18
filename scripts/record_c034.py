"""Single frozen C034 query-leaf campaign. Root owns all consumer execution."""
from pathlib import Path
from hashlib import sha256
import json,os,re,shutil,struct,subprocess,time
from campaign_entry import Entry,write_new,encoded
from record_c033 import plain,digest,configuration_inventory,suite_result,object_pair
from read_c034 import probes
ROOT=Path(__file__).resolve().parents[1];DOC=ROOT/'docs/development/C034';ART=ROOT/'artifacts/1'

def need(ok,message):
    if not ok:raise RuntimeError('C034_REFUSED: '+message)

def inventory(directory):
    result={}
    for parent,dirs,files in os.walk(directory,followlinks=False):
        plain(parent)
        for n in dirs:plain(Path(parent)/n)
        for n in files:
            p=plain(Path(parent)/n);need(p.is_file(),'non-file dependency');result[str(p)]=digest(p)
    return result

def main():
    entry=Entry.claim(ROOT,DOC/'evidence-recovery01')
    def qualify(entry):
        declared=(DOC/'DECLARATION_RECOVERY_01.json').read_bytes();d=json.loads(declared)
        review=(DOC/'SOURCE_REVIEW_RECOVERY_01.md').read_bytes();need(b'C034_QUERY_LEAF_RECOVERY01_PROTOCOL_ACCEPTED' in review,'independent review missing')
        need(not os.path.lexists(ART),'fresh build/artifact root')
        need(shutil.disk_usage(ROOT).free-d['max_artifact_bytes']>=d['minimum_free_bytes'],'storage headroom')
        for name in ['b','commands','m','t','cli','source']: (ART/name).mkdir(parents=True,exist_ok=False)
        commands=[];exes={}; cache=plain(d['cache']); home=plain(d['cargo_home']);tools=d['tools']
        env=d['environment'].copy();env.update({'CARGO_HOME':str(home),'CARGO_TARGET_DIR':str(ART/'b'),'CARGO_NET_OFFLINE':'true','CARGO_INCREMENTAL':'0','CARGO_BUILD_JOBS':'1','TEMP':str(ART/'m'),'TMP':str(ART/'m'),'C034_KERNEL32_LIB':d['kernel32'],'GIT_OPTIONAL_LOCKS':'0','PYTHONNOUSERSITE':'1','PYTHONDONTWRITEBYTECODE':'1'})
        configs={'compiler':configuration_inventory(ROOT,home,{}),'cache':configuration_inventory(cache,home,d['consumed_configuration_hashes'])}
        prior=plain(d['baseline_receipt']);need(digest(prior)==d['baseline_receipt_sha256'],'qualified baseline receipt');baseline=json.loads(prior.read_bytes())
        need(baseline['qualified_case_names']==178 and len(baseline['compiler_targets'])==33,'baseline qualified frontier')
        need(set(baseline['compiler_inputs'])<=set(d['compiler_inputs']),'every inherited compiler input declared')
        need({n for n,want in baseline['compiler_inputs'].items() if d['compiler_inputs'][n]!=want}=={'src/lib.rs'},'only inherited module registration changed')
        need(d['compiler_targets']=={**baseline['compiler_targets'],'v001_queries':['test','bin','tests/v001_queries.rs']},'exact inherited target closure')
        def dependencies():
            need(not os.path.lexists(Path(d['previous_failure']['workspace'])/'docs/development/C034/evidence-01/validation.json'),'failed receipt appeared')
            for field in ['sdk_library_hashes','clang_header_hashes','preserved_history_hashes']:
                for p,want in d[field].items():need(digest(p)==want,'dependency/history '+p)
            need(inventory(d['clang_header_root'])==d['clang_header_hashes'],'complete builtin header membership')
        def guard():
            entry.check();need((DOC/'DECLARATION_RECOVERY_01.json').read_bytes()==declared and (DOC/'SOURCE_REVIEW_RECOVERY_01.md').read_bytes()==review,'frozen declaration/review')
            for n,want in d['source_hashes'].items():need(digest(ROOT/n)==want,'source changed '+n)
            for tool in tools.values():need(digest(tool['path'])==tool['sha256'],'tool identity')
            for n,want in d['frontend_hashes'].items():need(digest(cache/n)==want,'selected frontend '+n)
            need(configuration_inventory(ROOT,home,{})==configs['compiler'],'compiler configuration')
            need(configuration_inventory(cache,home,d['consumed_configuration_hashes'])==configs['cache'],'frontend configuration')
            need(digest(prior)==d['baseline_receipt_sha256'],'baseline changed')
            for p,want in exes.items():need(digest(p)==want,'compiled executable changed')
            for name in ['git','clang','lld-link','python']:need(Path(shutil.which(name,path=env['PATH']) or '').resolve()==Path(tools[name]['path']).resolve(),'PATH shadow '+name)
        def run(name,argv,effective=None,timeout=1800):
            guard();index=len(commands);p=ART/'commands'/f'{index:02}-{name}';selected=env if effective is None else effective;start=time.perf_counter();code=None;exception=None;pending=None
            with p.with_suffix('.stdout').open('xb') as out,p.with_suffix('.stderr').open('xb') as err:
                try:code=subprocess.run(list(map(str,argv)),cwd=ROOT,env=selected,stdin=subprocess.DEVNULL,stdout=out,stderr=err,timeout=timeout).returncode
                except BaseException as error:pending=error;exception={'type':type(error).__name__,'message':str(error)}
            row={'index':index,'name':name,'argv':list(map(str,argv)),'cwd':str(ROOT),'environment':selected,'exit_code':code,'exception':exception,'elapsed_seconds':time.perf_counter()-start,'stdout':p.with_suffix('.stdout').relative_to(ROOT).as_posix(),'stderr':p.with_suffix('.stderr').relative_to(ROOT).as_posix(),'stdout_sha256':digest(p.with_suffix('.stdout')),'stderr_sha256':digest(p.with_suffix('.stderr'))}
            write_new(p.with_suffix('.json'),encoded(row));commands.append(row);print(f'{index:02} {name}: exit {code}',flush=True)
            if pending is not None:raise pending
            need(code==0,'command failed '+name);guard();return p.with_suffix('.stdout').read_bytes()
        guard();dependencies()
        for n,want in d['source_hashes'].items():
            p=ART/'source'/n;p.parent.mkdir(parents=True,exist_ok=True);write_new(p,(ROOT/n).read_bytes());need(digest(p)==want,'source archive')
        head=run('source-head',[tools['git']['path'],'rev-parse','HEAD']).decode().strip();need(('source_commit='+head).encode() in review,'reviewed frozen commit')
        status=run('source-status',[tools['git']['path'],'status','--porcelain','--untracked-files=all'])
        need(set(status.splitlines())=={b'?? docs/development/C034/SOURCE_REVIEW_RECOVERY_01.md',b'?? docs/development/C034/evidence-recovery01/.campaign-entry.json'} and len(status.splitlines())==2,'frozen tree and exactly admitted review/Entry')
        meta=json.loads(run('metadata',[tools['cargo']['path'],'metadata','--locked','--offline','--format-version','1']))
        need(len(meta['packages'])==2,'package closure');compiler=next(p for p in meta['packages'] if p['name']=='musicalqcompiler');language=next(p for p in meta['packages'] if p['name']=='musicalqlang')
        actual={t['name']:[t['kind'][0],t['crate_types'][0],Path(t['src_path']).relative_to(ROOT).as_posix()] for t in compiler['targets']};need(actual==d['compiler_targets'],'all target inventory including six examples')
        need(Path(language['manifest_path']).parent==cache and language['source']==d['frontend_source'],'exact cached frontend')
        built=[json.loads(line) for line in run('all-target-build',[tools['cargo']['path'],'test','--locked','--offline','--all-targets','--no-run','--message-format=json']).splitlines()]
        need([m for m in built if m['reason']=='build-finished']==[{'reason':'build-finished','success':True}],'complete build')
        artifacts=[m for m in built if m['reason']=='compiler-artifact' and m['package_id']==compiler['id']]
        need({m['target']['name'] for m in artifacts if m['profile']['test']}==set(actual),'every target built')
        suite=None;cli=None
        for m in artifacts:
            if m['executable'] is None:continue
            p=plain(m['executable']);need(p.is_relative_to(ART/'b'),'executable placement');exes[str(p)]=digest(p)
            if m['target']['name']=='v001_queries' and m['profile']['test']:need(suite is None,'unique query suite');suite=str(p)
            if m['target']['name']=='audioc' and not m['profile']['test']:need(cli is None,'unique CLI');cli=str(p)
        need(len(exes)==35 and suite is not None and cli is not None,'35 executable inventory')
        testenv=env.copy();testenv['MUSICALQ_TEST_ARTIFACT_ROOT']=str(ART/'t')
        tests=suite_result(run('query-suite',[suite,'--test-threads=1','--nocapture'],testenv),d['test_names']);observed=probes(ART/'t',DOC/'fixtures/golden.json')
        model=json.loads((ART/'t/decoder/audit.json').read_bytes());need(model['functions']==2 and model['interpreted_cases']>=8000,'independent Native model')
        mutations=int((ART/'t/mutations/rejections.txt').read_text());need(mutations>=50,'meaningful decode corruptions')
        pulse=ROOT/'docs/development/C028/fixtures/pulse.aud';wavs=[];objects=[]
        expected=struct.pack('<4sI8sIHHIIHH4sI',b'RIFF',420,b'WAVEfmt ',16,3,1,48000,192000,4,32,b'data',384)+b''.join(struct.pack('<I',0x3e800000 if(i//32)%2==0 else 0xbe800000)for i in range(96))
        for backend,opt,copies in [('native',3,1),('llvm',0,2),('llvm',3,2)]:
            pair=[]
            for copy in range(copies):
                out=ART/'cli'/f'internal-{backend}-{opt}-{copy}';run(out.name,[cli,'render',pulse,'--backend',backend,'--llvm-opt',opt,'--seconds','0.002','--out',out]);p=out/backend;need(p.with_suffix('.wav').read_bytes()==expected,'literal Pulse WAV');wavs.append({'path':p.with_suffix('.wav').relative_to(ROOT).as_posix(),'frames':96,'sha256':digest(p.with_suffix('.wav'))})
                if backend=='llvm':pair.append(p.with_suffix('.obj'))
            if pair:objects.append(object_pair(pair))
        for opt in [0,3]:
            for events in [False,True]:
                pair=[]
                for copy in range(2):
                    out=ART/'cli'/f'public-{opt}-{int(events)}-{copy}';argv=[cli,'build',pulse,'--abi','public','--backend','llvm','--llvm-opt',opt,'--out',out]
                    if events:argv+=['--public-events','on']
                    run(out.name,argv);pair.append(out/'public-llvm.obj')
                objects.append(object_pair(pair))
        # Source-identical old suites remain retained observations. Only fresh CLI outputs are a fresh None comparison.
        controls={};fresh=0;retained=0
        for field,locations in [('none_artifact_controls','none_artifact_locations'),('metadata_revision_controls','metadata_locations')]:
            for n,row in baseline[field].items():
                want=row if isinstance(row,str)else row['after_sha256'];old=plain(baseline[locations][n]);need(digest(old)==want,'retained complete control '+n)
                if n.startswith('artifacts/1/cli/'):
                    current=ROOT/n;need(digest(current)==want,'fresh complete None control '+n);fresh+=1
                else:current=old;retained+=1
                controls[n]={'sha256':want,'location':str(current),'kind':'fresh_cli' if n.startswith('artifacts/1/cli/') else 'retained_observation'}
        need(fresh==69 and retained==2088,'fresh/retained control accounting')
        need(len(commands)==18 and tests['passed']==9,'finite outer command frontier');guard();dependencies()
        hashes={};total=0
        for parent,dirs,files in os.walk(ART,followlinks=False):
            plain(parent)
            for n in dirs:plain(Path(parent)/n)
            for n in files:
                p=plain(Path(parent)/n);need(len(str(p))<=259,'artifact path bound');total+=p.stat().st_size;hashes[p.relative_to(ROOT).as_posix()]=digest(p)
        need(total<=d['max_artifact_bytes'] and shutil.disk_usage(ROOT).free>=d['minimum_free_bytes'],'terminal storage')
        return {'schema':1,'status':'C034_RECOVERY01_QUERY_LEAVES_PASS','source_commit':head,'declaration_sha256':sha256(declared).hexdigest(),'independent_source_review_sha256':sha256(review).hexdigest(),'source_hashes':d['source_hashes'],'compiler_inputs':d['compiler_inputs'],'compiler_targets':actual,'frontend_revision':d['frontend_revision'],'commands':commands,'executable_hashes':exes,'fresh_executable_count':35,'fresh_populated_suites':1,'fresh_tests':tests,'retained_case_count':178,'retained_case_receipt_sha256':d['baseline_receipt_sha256'],'old_suites_executed':False,'observations':observed,'native_model':model,'native_corruption_rejections':mutations,'literal_wavs':wavs,'deterministic_object_pairs':objects,'none_controls':controls,'fresh_none_control_count':69,'retained_none_control_count':2088,'artifact_hashes':hashes,'artifact_bytes':total,'tools':tools,'sdk_library_hashes':d['sdk_library_hashes'],'clang_header_hashes':d['clang_header_hashes'],'configuration_inventory':configs,'example_execution':False,'generator_module_cells':0,'frontend_owned_tests_executed':False,'doctests_executed':False,'performance_measured':False,'primary_promotion':False}
    result=entry.run(qualify);print(json.dumps({'status':result['status'],'fresh_tests':9,'calls':840,'old_suites_executed':False}),flush=True)
if __name__=='__main__':main()
