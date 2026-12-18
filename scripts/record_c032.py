"""Single fresh qualification of exact C030 intake plus the C027 object flag."""
from pathlib import Path
from hashlib import sha256
import json,os,re,shutil,struct,subprocess,time
from campaign_entry import Entry,write_new,encoded

ROOT=Path(__file__).resolve().parents[1]
DOC=ROOT/'docs/development/C032'
ART=ROOT/'artifacts/1'
TOKEN=b'"-mno-incremental-linker-compatible".into(), '
DECLARATION=DOC/'DECLARATION_RECOVERY_01.json'
REVIEW=DOC/'SOURCE_REVIEW_RECOVERY_01.md'

def need(condition,message):
    if not condition:raise RuntimeError('C032_REFUSED: '+message)
def plain(path):
    path=Path(path).absolute()
    need(path.resolve(strict=True)==path,'noncanonical path: '+str(path))
    for part in [path,*path.parents]:
        need(not part.is_symlink() and not part.is_junction(),'path alias: '+str(part))
        need(not (getattr(part.lstat(),'st_file_attributes',0)&0x400),'reparse path: '+str(part))
    return path
def digest(path):return sha256(plain(path).read_bytes()).hexdigest()
def configuration_inventory(cwd,cargo_home,allowed):
    cwd=plain(cwd);home=plain(cargo_home)
    candidates={p/'.cargo'/n for p in [cwd,*cwd.parents] for n in ['config','config.toml']}
    candidates.update(home/n for n in ['config','config.toml'])
    found={}
    for path in sorted(candidates,key=str):
        if os.path.lexists(path):
            need(str(path) in allowed,'unadmitted Cargo configuration: '+str(path))
            need(digest(path)==allowed[str(path)],'nonconsumed Cargo configuration differs')
            found[str(path)]=allowed[str(path)]
        else:found[str(path)]=None
    need({p for p,v in found.items() if v is not None}==set(allowed),'expected nonconsumed configuration absent')
    return found
def suite_result(raw,names):
    text=raw.decode('utf-8').replace('\r\n','\n')
    need('\r' not in text,'embedded carriage return')
    count=len(names);heading=f'running {count} '+('test' if count==1 else 'tests')
    need(text.splitlines().count(heading)==1,'suite heading')
    actual=re.findall(r'^test (.+) \.\.\. ok$',text,re.M)
    need(len(actual)==len(set(actual))==count and set(actual)==set(names),'exact suite case set')
    result=re.findall(r'^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in [0-9.]+s$',text,re.M)
    need(result==[(str(count),'0','0','0','0')],'suite counters')
    return {'passed':count,'names':sorted(actual),'failed':0,'ignored':0,'measured':0,'filtered':0}

def main():
    entry=Entry.claim(ROOT,DOC/'evidence-recovery01')
    def qualify(entry):
        declared=plain(DECLARATION).read_bytes();d=json.loads(declared)
        review=plain(REVIEW).read_bytes()
        need(b'C032_RECOVERY01_COMPOSED_SOURCE_AND_PROTOCOL_ACCEPTED' in review,'independent acceptance missing')
        need(d['decision']=='C032' and len(d['compiler_inputs'])==107 and len(d['owned_intake_paths'])==38,'intake shape')
        need(len(d['compiler_targets'])==32 and len(d['test_names'])==25 and sum(map(len,d['test_names'].values()))==154,'fixed target/case inventory')
        need(set(d['suite_suffix_bounds'])==set(d['test_names']),'complete suite path bounds')
        for index,name in enumerate(['lib',*sorted(n for n in d['test_names'] if n!='lib')]):
            need(len(str(ART/'t'/f'{index:02}'))+d['suite_suffix_bounds'][name]<=259,'predeclared suite path extent: '+name)
        need(not os.path.lexists(ART),'fresh artifact root required')
        for name,want in d['compiler_inputs'].items():
            if name in ['src/artifact.rs','src/public.rs']:
                data=(ROOT/name).read_bytes();need(data.count(TOKEN)==1,'two explicit object tokens')
                need(sha256(data.replace(TOKEN,b'',1)).hexdigest()==d['c030_compiler_inputs'][name],'inverse-token source equality')
            else:need(want==d['c030_compiler_inputs'][name],'unrelated compiler input changed')
        free=shutil.disk_usage(ROOT).free
        need(free-d['max_artifact_bytes']>=d['minimum_free_bytes'],'storage headroom')
        for path in [ART/'cargo-home',ART/'target',ART/'commands',ART/'temp',ART/'t',ART/'cli',ART/'source']:path.mkdir(parents=True,exist_ok=False)
        gitconfig=ART/'gitconfig';write_new(gitconfig,b'')
        env=d['environment'].copy();env.update({'CARGO_HOME':str(ART/'cargo-home'),'CARGO_TARGET_DIR':str(ART/'target'),
            'CARGO_NET_OFFLINE':'true','CARGO_INCREMENTAL':'0','CARGO_BUILD_JOBS':'1','GIT_CONFIG_NOSYSTEM':'1',
            'GIT_CONFIG_GLOBAL':str(gitconfig),'GIT_OPTIONAL_LOCKS':'0','TEMP':str(ART/'temp'),'TMP':str(ART/'temp'),
            'PYTHONNOUSERSITE':'1','PYTHONDONTWRITEBYTECODE':'1'})
        tools=d['tools'];commands=[];executables={};cache=None
        git=tools['git']['path'];cargo=tools['cargo']['path']
        language_root=Path('C:/Users/profe/OneDrive/Desktop/Codex Projects/MusicalQ/.work/integration')
        configurations={str(ROOT):configuration_inventory(ROOT,ART/'cargo-home',{}),
                        str(language_root):configuration_inventory(language_root,ART/'cargo-home',d['source_configuration_hashes'])}
        previous=d['previous_failure']
        previous_root=plain(previous['workspace'])
        previous_audit_path=previous_root/'docs/development/C032/FAILED_ATTEMPT_01.json'
        need(digest(previous_audit_path)==previous['audit_sha256'],'previous failed audit changed')
        previous_audit=json.loads(previous_audit_path.read_bytes())
        need(previous_audit['status']=='FAILED_OWNED_ENTRY_STATUS_ADMISSION_RETAINED' and previous_audit['commands_completed']==2
             and previous_audit['compiler_builds']==previous_audit['test_suite_executions']==previous_audit['native_executions']==0,'previous failure frontier')
        prior_paths={str(previous_root/name):want for field in ['source_hashes','artifact_hashes','entry_hashes'] for name,want in previous_audit[field].items()}
        prior_paths.update({str(previous_root/'docs/development/C032/DECLARATION_01.json'):previous_audit['declaration_sha256'],
                            str(previous_root/'docs/development/C032/SOURCE_REVIEW_01.md'):previous_audit['source_review_sha256']})
        prior_paths.update({str(Path(previous['root_stream_directory'])/name):want for name,want in previous_audit['root_stream_hashes'].items()})
        def guard():
            entry.check()
            need(plain(DECLARATION).read_bytes()==declared and plain(REVIEW).read_bytes()==review,'declaration/review changed')
            need(digest(previous_audit_path)==previous['audit_sha256'],'previous failed audit changed')
            for path,want in prior_paths.items():need(digest(path)==want,'previous failed evidence changed: '+path)
            need(not os.path.lexists(previous_root/'docs/development/C032/evidence-01/validation.json'),'failed receipt appeared')
            need(gitconfig.read_bytes()==b'','isolated Git configuration changed')
            for name,want in d['source_hashes'].items():need(digest(ROOT/name)==want,'source changed: '+name)
            for name in d['absent_historical_dlls']:need(not os.path.lexists(ROOT/name),'historical rejected DLL appeared')
            for name,t in tools.items():need(digest(t['path'])==t['sha256'],'tool changed: '+name)
            for path,want in d['external_library_hashes'].items():need(digest(path)==want,'SDK library changed: '+path)
            need(configuration_inventory(ROOT,ART/'cargo-home',{})==configurations[str(ROOT)],'consumed Cargo configurations changed')
            need(configuration_inventory(language_root,ART/'cargo-home',d['source_configuration_hashes'])==configurations[str(language_root)],'source Cargo configurations changed')
            for path,want in executables.items():need(digest(path)==want,'compiled executable changed')
            if cache is not None:
                need(configuration_inventory(cache,ART/'cargo-home',{str(cache/'.cargo/config.toml'):d['cache_configuration_sha256']})==configurations[str(cache)],'cache Cargo configuration changed')
                for field in ['frontend_hashes','frontend_metadata_target_hashes']:
                    for name,want in d[field].items():need(digest(cache/name)==want,'consumed frontend changed: '+name)
            for name in ['git','clang','lld-link','python']:
                need(Path(shutil.which(name,path=env['PATH']) or '').resolve()==Path(tools[name]['path']).resolve(),'PATH tool shadowed: '+name)
        def run(name,argv,effective=None,cwd=ROOT,timeout=1800):
            guard();selected=env if effective is None else effective
            index=len(commands);base=ART/'commands'/f'{index:02}-{name}'
            start=time.perf_counter()
            with base.with_suffix('.stdout').open('xb') as out,base.with_suffix('.stderr').open('xb') as err:
                try:
                    proc=subprocess.run(list(map(str,argv)),cwd=cwd,env=selected,stdin=subprocess.DEVNULL,stdout=out,stderr=err,timeout=timeout)
                    code=proc.returncode
                except subprocess.TimeoutExpired:
                    code='TIMEOUT'
            row={'index':index,'name':name,'argv':list(map(str,argv)),'cwd':str(cwd),'environment':selected,
                 'exit_code':code,'elapsed_seconds':time.perf_counter()-start,
                 'stdout':base.with_suffix('.stdout').relative_to(ROOT).as_posix(),'stderr':base.with_suffix('.stderr').relative_to(ROOT).as_posix(),
                 'stdout_sha256':digest(base.with_suffix('.stdout')),'stderr_sha256':digest(base.with_suffix('.stderr'))}
            write_new(base.with_suffix('.json'),encoded(row));commands.append(row)
            print(f'{index:02} {name}: exit {code}',flush=True)
            need(code==0,'command failed: '+name);guard()
            return base.with_suffix('.stdout').read_bytes()
        guard()
        head=run('source-head',[git,'rev-parse','HEAD']).decode().strip()
        need(run('source-status',[git,'status','--porcelain','--untracked-files=all'])==b'?? docs/development/C032/evidence-recovery01/.campaign-entry.json\n','unexpected source/evidence status')
        for name,want in d['source_hashes'].items():
            path=ART/'source'/name;path.parent.mkdir(parents=True,exist_ok=True);write_new(path,(ROOT/name).read_bytes());need(digest(path)==want,'source archive')
        versions={}
        for name in ['cargo','rustc','clang','lld-link']:
            versions[name]=run(name+'-version',[tools[name]['path'],'--version']).decode()
        need('1.90.0' in versions['cargo'] and '1.90.0' in versions['rustc'],'Rust version')
        need('22.1.8' in versions['clang'] and '22.1.8' in versions['lld-link'],'LLVM version')
        fetchenv=env.copy();fetchenv['CARGO_NET_OFFLINE']='false'
        run('local-fetch',[cargo,'fetch','--locked','--target','x86_64-pc-windows-msvc'],effective=fetchenv)
        metadata=json.loads(run('metadata',[cargo,'metadata','--offline','--locked','--format-version','1']))
        packages=metadata['packages'];compiler=next(p for p in packages if p['name']=='musicalqcompiler');language=next(p for p in packages if p['name']=='musicalqlang')
        need(len(packages)==2 and compiler['manifest_path']==str(ROOT/'Cargo.toml'),'package closure')
        actual={t['name']:[t['kind'][0],t['crate_types'][0],Path(t['src_path']).relative_to(ROOT).as_posix()] for t in compiler['targets']}
        need(actual==d['compiler_targets'],'metadata target inventory')
        need(language['source']=='git+file:///C:/Users/profe/OneDrive/Desktop/Codex%20Projects/MusicalQ/.work/integration?rev='+d['frontend_revision']+'#'+d['frontend_revision'],'actual Git source pin')
        cache=Path(language['manifest_path']).parent
        need(plain(cache).is_relative_to(ART/'cargo-home'),'foreign consumed cache')
        configurations[str(cache)]=configuration_inventory(cache,ART/'cargo-home',{str(cache/'.cargo/config.toml'):d['cache_configuration_sha256']})
        guard()
        need(run('cache-head',[git,'rev-parse','HEAD'],cwd=cache).decode().strip()==d['frontend_revision'],'actual checkout HEAD')
        need(run('cache-status',[git,'status','--porcelain','--untracked-files=all'],cwd=cache) in [b'',b'?? .cargo-ok\n',b'?? .cargo-ok\r\n'],'actual checkout dirty')
        raw=run('compile-all-targets',[cargo,'test','--release','--offline','--locked','--all-targets','--target','x86_64-pc-windows-msvc','--no-run','--message-format=json','-j1'])
        messages=[json.loads(line) for line in raw.splitlines()];need([m for m in messages if m['reason']=='build-finished']==[{'reason':'build-finished','success':True}],'Cargo build-finished')
        built=[m for m in messages if m['reason']=='compiler-artifact' and m['package_id']==compiler['id']]
        need({m['target']['name'] for m in built if m['profile']['test']}==set(d['compiler_targets']),'compiled complete target inventory')
        binaries=[m for m in built if m['executable'] is not None];need(len(binaries)==33,'executable artifact count')
        suites={};cli=None
        for m in binaries:
            path=plain(m['executable']);need(path.is_relative_to(ART/'target') and path.is_file(),'executable outside fresh target')
            executables[str(path)]=digest(path);name=m['target']['name'];kind=m['target']['kind']
            if m['profile']['test'] and kind in [['lib'],['test']]:
                label='lib' if kind==['lib'] else name;need(label not in suites,'duplicate suite');suites[label]=str(path)
            if kind==['bin'] and name=='audioc' and not m['profile']['test']:need(cli is None,'duplicate CLI');cli=str(path)
        need(set(suites)==set(d['test_names']) and cli is not None and len(executables)==33,'test/CLI artifact mapping')
        tests=[]
        for index,name in enumerate(['lib',*sorted(n for n in suites if n!='lib')]):
            tr=ART/'t'/f'{index:02}';tmp=ART/'temp'/f'{index:02}';tr.mkdir();tmp.mkdir()
            effective=env.copy();effective.update({'MUSICALQ_TEST_ARTIFACT_ROOT':str(tr),'TEMP':str(tmp),'TMP':str(tmp)})
            raw=run('suite-'+name,[suites[name],'--test-threads=1','--nocapture'],effective=effective)
            tests.append({'name':name,'artifact_root':tr.relative_to(ROOT).as_posix(),'executable':suites[name],**suite_result(raw,d['test_names'][name])})
        native={};nt=ART/'t'/'13'/'native-tables'
        for name,want in d['native_output_controls'].items():
            need(digest(nt/name)==want,'Native output changed: '+name);native[name]=want
        need(len(native)==24,'Native controls count')
        pulse=ROOT/'docs/development/C028/fixtures/pulse.aud'
        expected=struct.pack('<4sI8sIHHIIHH4sI',b'RIFF',420,b'WAVEfmt ',16,3,1,48000,192000,4,32,b'data',384)
        expected+=b''.join(struct.pack('<I',0x3e800000 if (i//32)%2==0 else 0xbe800000) for i in range(96))
        wavs=[];objects=[]
        for backend,opt,copies in [('native',3,1),('llvm',0,2),('llvm',3,2)]:
            pair=[]
            for copy in range(copies):
                out=ART/'cli'/f'internal-{backend}-{opt}-{copy}'
                run(out.name,[cli,'render',str(pulse),'--backend',backend,'--llvm-opt',str(opt),'--seconds','0.002','--out',str(out)])
                base=out/backend;need(base.with_suffix('.wav').read_bytes()==expected,'literal nonzero Pulse WAV')
                wavs.append({'path':base.with_suffix('.wav').relative_to(ROOT).as_posix(),'sha256':digest(base.with_suffix('.wav')),'frames':96})
                if backend=='llvm':pair.append(base.with_suffix('.obj'))
            if pair:objects.append(object_pair(pair))
        for opt in [0,3]:
            for events in [False,True]:
                pair=[]
                for copy in range(2):
                    out=ART/'cli'/f'public-{opt}-{int(events)}-{copy}'
                    argv=[cli,'build',str(pulse),'--abi','public','--backend','llvm','--llvm-opt',str(opt),'--out',str(out)]
                    if events:argv+=['--public-events','on']
                    run(out.name,argv);pair.append(out/'public-llvm.obj')
                objects.append(object_pair(pair))
        need(len(commands)==49 and len(tests)==25 and sum(t['passed'] for t in tests)==154,'fixed command/test count')
        guard()
        hashes={};total=0
        for directory,dirs,files in os.walk(ART,followlinks=False):
            plain(directory)
            for name in dirs:plain(Path(directory)/name)
            for name in files:
                path=plain(Path(directory)/name);need(path.is_file(),'non-file artifact')
                need(len(str(path))<=259,'actual path extent');total+=path.stat().st_size;hashes[path.relative_to(ROOT).as_posix()]=digest(path)
        need(total<=d['max_artifact_bytes'] and shutil.disk_usage(ROOT).free>=d['minimum_free_bytes'],'terminal storage')
        return {'schema':1,'decision':'C032','status':'C032_RECOVERY01_COMPOSED_SOURCE_QUALIFICATION_PASS','source_commit':head,
                'declaration_sha256':sha256(declared).hexdigest(),'independent_source_review_sha256':sha256(review).hexdigest(),
                'compiler_inputs':d['compiler_inputs'],'source_hashes':d['source_hashes'],'frontend_revision':d['frontend_revision'],
                'compiler_targets':actual,'executable_hashes':executables,'tests':tests,'commands':commands,
                'native_output_controls':native,'literal_wavs':wavs,'deterministic_object_pairs':objects,
                'artifact_hashes':hashes,'artifact_bytes':total,'tools':tools,'versions':versions,'consumed_frontend':str(cache),
                'configuration_inventories':configurations,'sdk_library_hashes':d['external_library_hashes'],'suite_suffix_bounds':d['suite_suffix_bounds'],
                'previous_failure':previous,'preserved_failure_identities':len(prior_paths),'actual_producing_attempts':2,'unchanged_reruns':0,
                'example_execution':False,'frontend_owned_tests_executed':False,'doctests_executed':False,'performance_measured':False,'primary_promotion':False}
    result=entry.run(qualify)
    print(json.dumps({'status':result['status'],'tests':sum(t['passed'] for t in result['tests']),'commands':len(result['commands'])}),flush=True)

def object_pair(paths):
    first,second=[p.read_bytes() for p in paths]
    need(first==second,'complete object pair differs')
    need(len(first)>=20 and struct.unpack_from('<H',first)[0]==0x8664 and first[4:8]==b'\0'*4,'actual x64 COFF timestamp')
    return {'paths':[p.relative_to(ROOT).as_posix() for p in paths],'sha256':sha256(first).hexdigest(),'bytes':len(first),'timestamp':0}

if __name__=='__main__':main()
