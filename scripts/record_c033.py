"""Qualify retained passing C033 observations and freshly execute only pending CLI controls."""
from pathlib import Path
from hashlib import sha256
import json,os,re,shutil,struct,subprocess,time
from campaign_entry import Entry,write_new,encoded
ROOT=Path(__file__).resolve().parents[1];DOC=ROOT/'docs/development/C033';ART=ROOT/'artifacts/1'
DECLARATION=DOC/'DECLARATION_RECOVERY_03.json';REVIEW=DOC/'SOURCE_REVIEW_RECOVERY_03.md'
def need(condition,message):
    if not condition:raise RuntimeError('C033_RECOVERY03_REFUSED: '+message)
def plain(path):
    path=Path(path).absolute();need(path.resolve(strict=True)==path,'noncanonical path: '+str(path))
    for part in [path,*path.parents]:
        need(not part.is_symlink() and not part.is_junction(),'path alias: '+str(part))
        need(not (getattr(part.lstat(),'st_file_attributes',0)&0x400),'reparse path: '+str(part))
    return path
def digest(path):return sha256(plain(path).read_bytes()).hexdigest()
def configuration_inventory(cwd,cargo_home,allowed):
    cwd=plain(cwd);home=plain(cargo_home)
    candidates={p/'.cargo'/n for p in [cwd,*cwd.parents] for n in ['config','config.toml']}
    candidates.update(home/n for n in ['config','config.toml']);found={}
    for path in sorted(candidates,key=str):
        if os.path.lexists(path):
            need(str(path) in allowed,'unadmitted Cargo configuration: '+str(path))
            need(digest(path)==allowed[str(path)],'nonconsumed Cargo configuration differs');found[str(path)]=allowed[str(path)]
        else:found[str(path)]=None
    need({p for p,v in found.items() if v is not None}==set(allowed),'expected configuration absent');return found
def suite_result(raw,names):
    text=raw.decode().replace('\r\n','\n');need('\r' not in text,'embedded carriage return')
    count=len(names);need(text.splitlines().count(f'running {count} '+('test' if count==1 else 'tests'))==1,'suite heading')
    actual=re.findall(r'^test (.+) \.\.\. ok$',text,re.M)
    need(len(actual)==len(set(actual))==count and set(actual)==set(names),'exact suite case set')
    result=re.findall(r'^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured; (\d+) filtered out; finished in [0-9.]+s$',text,re.M)
    need(result==[(str(count),'0','0','0','0')],'suite counters')
    return {'passed':count,'names':sorted(actual),'failed':0,'ignored':0,'measured':0,'filtered':0}
def full_artifact_check(workspace,hashes):
    actual={};total=0
    for directory,dirs,files in os.walk(workspace/'artifacts/1',followlinks=False):
        plain(directory)
        for name in dirs:plain(Path(directory)/name)
        for name in files:
            p=plain(Path(directory)/name);need(p.is_file(),'nonfile artifact')
            need(len(str(p))<=259,'artifact path extent');total+=p.stat().st_size
            actual[p.relative_to(workspace).as_posix()]=digest(p)
    need(actual==hashes,'complete retained artifact membership/bytes changed');return total
def main():
    entry=Entry.claim(ROOT,DOC/'evidence-recovery03')
    def qualify(entry):
        declared=plain(DECLARATION).read_bytes();d=json.loads(declared);review=plain(REVIEW).read_bytes()
        need(b'C033_RECOVERY03_RETAINED_ONLY_PROTOCOL_ACCEPTED' in review,'independent acceptance missing')
        need(d['producing_attempts']==4 and d['expected_fresh_outer_commands']==15,'declared producing counts')
        need(len(d['compiler_inputs'])==121 and len(d['source_hashes'])==131 and len(d['compiler_targets'])==33,'source/target inventory')
        need(len(d['test_names'])==26 and sum(map(len,d['test_names'].values()))==178,'case inventory')
        need(set(d['suite_suffix_bounds'])==set(d['test_names']),'complete suite path bounds')
        for index,name in enumerate(['lib',*sorted(n for n in d['test_names'] if n!='lib')]):
            need(len(str(ART/'t'/f'{index:02}'))+d['suite_suffix_bounds'][name]<=259,'suite path extent')
        need(not os.path.lexists(ART),'fresh artifact root required')
        for n,want in d['compiler_inputs'].items():need(digest(ROOT/n)==want,'complete compiler input: '+n)
        old=plain(d['retained']['workspace']);audit_path=old/'docs/development/C033/FAILED_RECOVERY_01.json'
        need(digest(audit_path)==d['retained']['audit_sha256'],'retained audit changed');audit=json.loads(audit_path.read_bytes())
        olddecl=old/'docs/development/C033/DECLARATION_RECOVERY_01.json'
        need(digest(olddecl)==audit['declaration_sha256'],'retained declaration changed');od=json.loads(olddecl.read_bytes())
        need({n for n in d['compiler_inputs'] if d['compiler_inputs'][n]!=od['compiler_inputs'][n]}=={'tests/v001_foundation.rs'},'R1 only active fixture differs')
        old2=plain(d['retained_recovery02']['workspace']);audit2path=old2/'docs/development/C033/FAILED_RECOVERY_02.json'
        need(digest(audit2path)==d['retained_recovery02']['audit_sha256'],'R2 audit changed');audit2=json.loads(audit2path.read_bytes())
        od2=json.loads((old2/'docs/development/C033/DECLARATION_RECOVERY_02.json').read_bytes())
        need(d['compiler_inputs']==od2['compiler_inputs'],'all121 compiler inputs differ from R2')
        need(audit2['status']=='FAILED_DUPLICATE_NATIVE_METADATA_GATE_AFTER_ALL_CASES_PASS' and len(audit2['commands'])==8,'R2 failed frontier')
        need(audit2['new_suite_observations']['passed']==24 and audit2['new_suite_observations']['failed']==0,'R2 passing corrected observations')
        need(not os.path.lexists(old2/'docs/development/C033/evidence-recovery02/validation.json'),'R2 failed receipt appeared')
        need(full_artifact_check(old2,audit2['artifact_hashes'])==audit2['artifact_bytes'],'R2 full retained artifacts')
        need(d['compiler_targets']==od['compiler_targets'] and d['test_names']==od['test_names'],'retained target/names differ')
        for key in ['frontend_revision','frontend_hashes','frontend_metadata_target_hashes','tools','external_library_hashes','baseline','native_output_controls','source_configuration_hashes']:
            need(d[key]==od[key],'unchanged production dependency/control: '+key)
        need(audit['status']=='FAILED_NEW_FOUNDATION_FIXTURES_AFTER_INHERITED_PASS' and len(audit['commands'])==37,'retained failed frontier')
        need(audit['new_suite_observations']['passed']==22 and audit['new_suite_observations']['failed']==2,'retained new failures')
        need(not os.path.lexists(old/'docs/development/C033/evidence-recovery01/validation.json'),'failed receipt appeared')
        need(full_artifact_check(old,audit['artifact_hashes'])==audit['artifact_bytes'],'retained artifact bytes')
        need(shutil.disk_usage(ROOT).free-d['max_artifact_bytes']>=d['minimum_free_bytes'],'storage headroom')
        for path in [ART/'h',ART/'b',ART/'commands',ART/'m',ART/'t',ART/'cli',ART/'source']:path.mkdir(parents=True,exist_ok=False)
        gitconfig=ART/'gitconfig';write_new(gitconfig,b'')
        env=d['environment'].copy();env.update({'CARGO_HOME':str(ART/'h'),'CARGO_TARGET_DIR':str(ART/'b'),'CARGO_NET_OFFLINE':'true',
            'CARGO_INCREMENTAL':'0','CARGO_BUILD_JOBS':'1','GIT_CONFIG_NOSYSTEM':'1','GIT_CONFIG_GLOBAL':str(gitconfig),
            'GIT_OPTIONAL_LOCKS':'0','TEMP':str(ART/'m'),'TMP':str(ART/'m'),'PYTHONNOUSERSITE':'1','PYTHONDONTWRITEBYTECODE':'1'})
        tools=d['tools'];commands=[];cache=None;fresh_exes={}
        language_root=Path('C:/Users/profe/OneDrive/Desktop/Codex Projects/MusicalQ/.work/completion-v001-03')
        configurations={str(ROOT):configuration_inventory(ROOT,ART/'h',{}),str(language_root):configuration_inventory(language_root,ART/'h',d['source_configuration_hashes'])}
        baseline=d['baseline'];base=plain(baseline['workspace']);base_receipt=base/'docs/development/C032/evidence-recovery01/validation.json'
        prior_paths={str(base/n):want for field in ['source_hashes','stable_artifact_hashes','metadata_revision_controls'] for n,want in baseline[field].items()}
        prior_paths.update({str(old/n):want for n,want in audit['source_hashes'].items()})
        prior_paths.update(od['previous_failure']['file_hashes']);prior_paths.update(d['retained']['witness_hashes'])
        prior_paths.update(audit['compiled_executables_post_failure_hashes'])
        prior_paths[str(audit_path)]=d['retained']['audit_sha256']
        prior_paths[str(audit2path)]=d['retained_recovery02']['audit_sha256']
        prior_paths.update({str(old2/n):want for n,want in audit2['source_hashes'].items()})
        prior_paths.update(d['retained_recovery02']['witness_hashes']);prior_paths.update(audit2['compiled_executables_post_failure_hashes'])
        for c in audit2['commands']:
            for suffix in ['stdout','stderr']:prior_paths[str(old2/c[suffix])]=c[suffix+'_sha256']
            record=old2/'artifacts/1/commands'/f"{c['index']:02}-{c['name']}.json"
            need(json.loads(record.read_bytes())==c,'R2 exact command row');prior_paths[str(record)]=audit2['artifact_hashes'][record.relative_to(old2).as_posix()]
        for c in audit['commands']:
            need(c['index'] in range(37),'old index')
            for suffix in ['stdout','stderr']:prior_paths[str(old/c[suffix])]=c[suffix+'_sha256']
            record=old/'artifacts/1/commands'/f"{c['index']:02}-{c['name']}.json"
            need(json.loads(record.read_bytes())==c,'retained exact command row');prior_paths[str(record)]=audit['artifact_hashes'][record.relative_to(old).as_posix()]
        def guard():
            entry.check();need(DECLARATION.read_bytes()==declared and REVIEW.read_bytes()==review,'declaration/review changed')
            for p,want in prior_paths.items():need(digest(p)==want,'retained identity changed: '+p)
            need(digest(base_receipt)==baseline['validation_sha256'],'C032 receipt changed')
            need(not os.path.lexists(old/'docs/development/C033/evidence-recovery01/validation.json'),'failed receipt appeared')
            need(not os.path.lexists(old2/'docs/development/C033/evidence-recovery02/validation.json'),'R2 failed receipt appeared')
            need(not os.path.lexists(Path(od['previous_failure']['workspace'])/'docs/development/C033/evidence-01/validation.json'),'original failed receipt appeared')
            for n,want in d['source_hashes'].items():need(digest(ROOT/n)==want,'source changed: '+n)
            for n in d['absent_historical_dlls']:need(not os.path.lexists(ROOT/n),'historical DLL appeared')
            for t in tools.values():need(digest(t['path'])==t['sha256'],'tool changed')
            for p,want in d['external_library_hashes'].items():need(digest(p)==want,'SDK changed')
            for p,want in fresh_exes.items():need(digest(p)==want,'fresh executable changed')
            need(gitconfig.read_bytes()==b'','Git configuration changed')
            need(configuration_inventory(ROOT,ART/'h',{})==configurations[str(ROOT)],'consumed config changed')
            need(configuration_inventory(language_root,ART/'h',d['source_configuration_hashes'])==configurations[str(language_root)],'source config changed')
            if cache is not None:
                need(configuration_inventory(cache,ART/'h',{str(cache/'.cargo/config.toml'):d['cache_configuration_sha256']})==configurations[str(cache)],'cache config changed')
                for field in ['frontend_hashes','frontend_metadata_target_hashes']:
                    for n,want in d[field].items():need(digest(cache/n)==want,'frontend changed: '+n)
            for name in ['git','clang','lld-link','python']:
                need(Path(shutil.which(name,path=env['PATH']) or '').resolve()==Path(tools[name]['path']).resolve(),'PATH tool shadowed')
        def run(name,argv,effective=None,cwd=ROOT,timeout=1800):
            guard();selected=env if effective is None else effective;index=len(commands);prefix=ART/'commands'/f'{index:02}-{name}'
            start=time.perf_counter();pending=None;exception=None;code=None
            with prefix.with_suffix('.stdout').open('xb') as out,prefix.with_suffix('.stderr').open('xb') as err:
                try:code=subprocess.run(list(map(str,argv)),cwd=cwd,env=selected,stdin=subprocess.DEVNULL,stdout=out,stderr=err,timeout=timeout).returncode
                except BaseException as error:pending=error;exception={'type':type(error).__name__,'message':str(error)}
            row={'index':index,'name':name,'argv':list(map(str,argv)),'cwd':str(cwd),'environment':selected,'exit_code':code,'exception':exception,
                'elapsed_seconds':time.perf_counter()-start,'stdout':prefix.with_suffix('.stdout').relative_to(ROOT).as_posix(),
                'stderr':prefix.with_suffix('.stderr').relative_to(ROOT).as_posix(),'stdout_sha256':digest(prefix.with_suffix('.stdout')),'stderr_sha256':digest(prefix.with_suffix('.stderr'))}
            write_new(prefix.with_suffix('.json'),encoded(row));commands.append(row);print(f'{index:02} {name}: exit {code}',flush=True)
            if pending is not None:raise pending
            need(code==0,'command failed: '+name);guard();return prefix.with_suffix('.stdout').read_bytes()
        guard();git=tools['git']['path'];cargo=tools['cargo']['path']
        head=run('source-head',[git,'rev-parse','HEAD']).decode().strip()
        need(run('source-status',[git,'status','--porcelain','--untracked-files=all'])==b'?? docs/development/C033/evidence-recovery03/.campaign-entry.json\n','unexpected source status')
        for n,want in d['source_hashes'].items():
            path=ART/'source'/n;path.parent.mkdir(parents=True,exist_ok=True);write_new(path,(ROOT/n).read_bytes());need(digest(path)==want,'source archive')
        versions={}
        for c in audit['commands'][2:6]:
            need(c['exit_code']==0 and c['exception'] is None,'retained version query failed');versions[c['name'].removesuffix('-version')]=(old/c['stdout']).read_bytes().decode()
        need('1.90.0' in versions['cargo'] and '1.90.0' in versions['rustc'] and '22.1.8' in versions['clang'] and '22.1.8' in versions['lld-link'],'retained versions')
        metadata=json.loads((old2/audit2['commands'][3]['stdout']).read_bytes())
        need(len(metadata['packages'])==2,'retained R2 package closure');compiler=next(p for p in metadata['packages'] if p['name']=='musicalqcompiler');language=next(p for p in metadata['packages'] if p['name']=='musicalqlang')
        need(compiler['manifest_path']==str(old2/'Cargo.toml'),'retained R2 manifest')
        actual={t['name']:[t['kind'][0],t['crate_types'][0],Path(t['src_path']).relative_to(old2).as_posix()] for t in compiler['targets']};need(actual==d['compiler_targets'],'retained complete target inventory')
        need(language['source']=='git+file:///C:/Users/profe/OneDrive/Desktop/Codex%20Projects/MusicalQ/.work/completion-v001-03?rev='+d['frontend_revision']+'#'+d['frontend_revision'],'retained frontend source')
        cache=plain(Path(language['manifest_path']).parent);need(cache.is_relative_to(old2/'artifacts/1/h'),'foreign retained cache')
        configurations[str(cache)]=configuration_inventory(cache,ART/'h',{str(cache/'.cargo/config.toml'):d['cache_configuration_sha256']})
        need((old2/audit2['commands'][4]['stdout']).read_bytes().decode().strip()==d['frontend_revision'],'retained cache HEAD')
        need((old2/audit2['commands'][5]['stdout']).read_bytes() in [b'',b'?? .cargo-ok\n',b'?? .cargo-ok\r\n'],'retained cache status');guard()
        oldmeta=json.loads((old/audit['commands'][7]['stdout']).read_bytes());oldcompiler=next(p for p in oldmeta['packages'] if p['name']=='musicalqcompiler')
        oldbuild=[json.loads(line) for line in (old/audit['commands'][10]['stdout']).read_bytes().splitlines()]
        need([m for m in oldbuild if m['reason']=='build-finished']==[{'reason':'build-finished','success':True}],'retained build-finished')
        oldbuilt=[m for m in oldbuild if m['reason']=='compiler-artifact' and m['package_id']==oldcompiler['id']]
        need({m['target']['name'] for m in oldbuilt if m['profile']['test']}==set(actual),'retained all-target inventory')
        retained_exes={};retained_profiles={};old_suite_exes={}
        for m in oldbuilt:
            if m['executable'] is None or not m['profile']['test'] or m['target']['name'] in ['v001_foundation','audioc']:continue
            p=plain(m['executable']);need(p.is_relative_to(old/'artifacts/1/b'),'retained executable outside build root')
            target=m['target'];name=target['name'];need([target['kind'][0],target['crate_types'][0],Path(target['src_path']).relative_to(old).as_posix()]==actual[name],'retained target identity')
            retained_exes[str(p)]=audit['compiled_executables_post_failure_hashes'][str(p)];retained_profiles[name]=str(p)
            if target['kind'] in [['lib'],['test']]:old_suite_exes['lib' if target['kind']==['lib'] else name]=str(p)
        need(len(retained_exes)==len(retained_profiles)==31 and set(old_suite_exes)==set(d['test_names'])-{'v001_foundation'},'retained profile/suite closure')
        tests=[]
        for c in audit['commands'][11:36]:
            name=c['name'].removeprefix('suite-');need(c['exit_code']==0 and c['exception'] is None and c['argv']==[old_suite_exes[name],'--test-threads=1','--nocapture'],'retained suite invocation')
            tests.append({'name':name,'executable':old_suite_exes[name],'artifact_root':c['environment']['MUSICALQ_TEST_ARTIFACT_ROOT'],
                'provenance':{'kind':'retained_success','workspace':str(old),'source_commit':audit['source_commit'],'command_index':c['index']},**suite_result((old/c['stdout']).read_bytes(),d['test_names'][name])})
        need(len(tests)==25 and sum(t['passed'] for t in tests)==154,'retained exact case total')
        messages=[json.loads(line) for line in (old2/audit2['commands'][6]['stdout']).read_bytes().splitlines()]
        need([m for m in messages if m['reason']=='build-finished']==[{'reason':'build-finished','success':True}],'retained R2 build-finished')
        built=[m for m in messages if m['reason']=='compiler-artifact' and m['package_id']==compiler['id']]
        need({m['target']['name'] for m in built if m['profile']['test']}=={'v001_foundation','audioc'},'retained R2 compiled target set')
        binaries=[m for m in built if m['executable'] is not None];need(len(binaries)==3,'retained R2 executable count');suite=None;cli=None;corrected_exes={}
        for m in binaries:
            path=plain(m['executable']);need(path.is_relative_to(old2/'artifacts/1/b'),'R2 executable outside build root')
            need(digest(path)==audit2['compiled_executables_post_failure_hashes'][str(path)],'R2 executable changed');corrected_exes[str(path)]=digest(path)
            target=m['target'];need([target['kind'][0],target['crate_types'][0],Path(target['src_path']).relative_to(old2).as_posix()]==actual[target['name']],'R2 target identity')
            if target['name']=='v001_foundation' and m['profile']['test'] and target['kind']==['test']:need(suite is None,'duplicate suite');suite=str(path)
            if target['name']=='audioc' and not m['profile']['test'] and target['kind']==['bin']:need(cli is None,'duplicate CLI');cli=str(path)
        need(len(corrected_exes)==3 and suite is not None and cli is not None,'retained R2 binary mapping');guard()
        c=audit2['commands'][7];need(c['exit_code']==0 and c['exception'] is None and c['argv']==[suite,'--test-threads=1','--nocapture'],'retained R2 suite invocation')
        tests.append({'name':'v001_foundation','executable':suite,'artifact_root':c['environment']['MUSICALQ_TEST_ARTIFACT_ROOT'],
            'provenance':{'kind':'retained_success','workspace':str(old2),'source_commit':audit2['source_commit'],'command_index':7},**suite_result((old2/c['stdout']).read_bytes(),d['test_names']['v001_foundation'])})
        native={};nt=old/'artifacts/1/t/13/native-tables'
        for n,want in d['native_output_controls'].items():
            current=nt/n;relative=current.relative_to(old).as_posix()
            if relative in baseline['metadata_revision_controls']:
                need(baseline['metadata_revision_controls'][relative]==want,'Native metadata baseline overlap')
                before=(base/relative).read_bytes();need(digest(base/relative)==want,'Native metadata old hash')
                need(current.read_bytes()==before.replace(baseline['frontend_revision'].encode(),d['frontend_revision'].encode()),'Native complete metadata differs: '+n)
                classification='revision_token_only'
            else:
                need(digest(current)==want,'Native complete output differs: '+n);classification='complete_bytes_equal'
            native[n]={'classification':classification,'before_sha256':want,'after_sha256':digest(current)}
        need(sum(row['classification']=='complete_bytes_equal' for row in native.values())==21 and sum(row['classification']=='revision_token_only' for row in native.values())==3,'Native complete classification counts')
        pulse=ROOT/'docs/development/C028/fixtures/pulse.aud'
        expected=struct.pack('<4sI8sIHHIIHH4sI',b'RIFF',420,b'WAVEfmt ',16,3,1,48000,192000,4,32,b'data',384)
        expected+=b''.join(struct.pack('<I',0x3e800000 if (i//32)%2==0 else 0xbe800000) for i in range(96));wavs=[];objects=[]
        for backend,opt,copies in [('native',3,1),('llvm',0,2),('llvm',3,2)]:
            pair=[]
            for copy in range(copies):
                out=ART/'cli'/f'internal-{backend}-{opt}-{copy}';run(out.name,[cli,'render',str(pulse),'--backend',backend,'--llvm-opt',str(opt),'--seconds','0.002','--out',str(out)])
                p=out/backend;need(p.with_suffix('.wav').read_bytes()==expected,'literal nonzero Pulse WAV');wavs.append({'path':p.with_suffix('.wav').relative_to(ROOT).as_posix(),'sha256':digest(p.with_suffix('.wav')),'frames':96})
                if backend=='llvm':pair.append(p.with_suffix('.obj'))
            if pair:objects.append(object_pair(pair))
        for opt in [0,3]:
            for events in [False,True]:
                pair=[]
                for copy in range(2):
                    out=ART/'cli'/f'public-{opt}-{int(events)}-{copy}';argv=[cli,'build',str(pulse),'--abi','public','--backend','llvm','--llvm-opt',str(opt),'--out',str(out)]
                    if events:argv+=['--public-events','on']
                    run(out.name,argv);pair.append(out/'public-llvm.obj')
                objects.append(object_pair(pair))
        none_artifacts={};none_locations={};metadata_controls={};metadata_locations={}
        def current(n):
            need(n.startswith(('artifacts/1/t/','artifacts/1/cli/')),'unadmitted baseline corpus path');return (old if n.startswith('artifacts/1/t/') else ROOT)/n
        for n,want in baseline['stable_artifact_hashes'].items():
            p=current(n);need(digest(p)==want,'complete None artifact differs: '+n);none_artifacts[n]=want;none_locations[n]=str(p)
        for n,control in baseline['metadata_revision_controls'].items():
            p=current(n);before=(base/n).read_bytes();need(digest(base/n)==control,'baseline metadata changed')
            need(p.read_bytes()==before.replace(baseline['frontend_revision'].encode(),d['frontend_revision'].encode()),'None metadata differs: '+n)
            metadata_controls[n]={'before_sha256':control,'after_sha256':digest(p)};metadata_locations[n]=str(p)
        need(len(native)==24 and len(none_artifacts)==1743 and len(metadata_controls)==414,'complete control counts')
        need(len(commands)==15 and len(tests)==26 and sum(t['passed'] for t in tests)==178,'composed count')
        guard();need(full_artifact_check(old,audit['artifact_hashes'])==audit['artifact_bytes'],'terminal R1 retained byte extent')
        need(full_artifact_check(old2,audit2['artifact_hashes'])==audit2['artifact_bytes'],'terminal R2 retained byte extent')
        hashes={};total=0
        for directory,dirs,files in os.walk(ART,followlinks=False):
            plain(directory)
            for name in dirs:plain(Path(directory)/name)
            for name in files:
                p=plain(Path(directory)/name);need(p.is_file() and len(str(p))<=259,'fresh artifact extent');total+=p.stat().st_size;hashes[p.relative_to(ROOT).as_posix()]=digest(p)
        need(total<=d['max_artifact_bytes'] and shutil.disk_usage(ROOT).free>=d['minimum_free_bytes'],'terminal storage')
        return {'schema':1,'decision':'C033','status':'C033_RECOVERY03_RETAINED_COMPLETION_FOUNDATION_QUALIFICATION_PASS','source_commit':head,
            'declaration_sha256':sha256(declared).hexdigest(),'independent_source_review_sha256':sha256(review).hexdigest(),
            'compiler_inputs':d['compiler_inputs'],'source_hashes':d['source_hashes'],'frontend_revision':d['frontend_revision'],'compiler_targets':actual,
            'executable_hashes':{**retained_exes,**corrected_exes},'retained_executable_count':34,'fresh_executable_count':0,'retained_recovery01_executable_count':31,'retained_recovery02_executable_count':3,
            'tests':tests,'commands':commands,'retained_successful_commands':audit['commands'][:36],'retained_failed_command':audit['commands'][36],
            'native_output_controls':native,'literal_wavs':wavs,'deterministic_object_pairs':objects,'artifact_hashes':hashes,'artifact_bytes':total,
            'retained_recovery02':d['retained_recovery02'],'retained_recovery02_artifact_hashes':audit2['artifact_hashes'],'retained_recovery02_artifact_bytes':audit2['artifact_bytes'],
            'retained_recovery02_successful_commands':audit2['commands'],'retained':d['retained'],'retained_artifact_hashes':audit['artifact_hashes'],'retained_artifact_bytes':audit['artifact_bytes'],
            'tools':tools,'versions':versions,'versions_provenance':'retained exact successful version queries; unchanged tool bytes guarded',
            'consumed_frontend':str(cache),'configuration_inventories':configurations,'sdk_library_hashes':d['external_library_hashes'],'baseline':baseline,
            'none_artifact_controls':none_artifacts,'none_artifact_locations':none_locations,'metadata_revision_controls':metadata_controls,'metadata_locations':metadata_locations,
            'actual_producing_attempts':4,'unchanged_reruns':0,'qualified_case_names':178,'case_execution_history':{'recovery01_passed':176,'recovery01_failed':2,'recovery02_passed':24},
            'fresh_all_target_build':False,'retained_all_target_build':True,'fresh_populated_suites':0,'retained_populated_suites':26,
            'example_execution':False,'frontend_owned_tests_executed':False,'doctests_executed':False,'performance_measured':False,'primary_promotion':False}
    result=entry.run(qualify);print(json.dumps({'status':result['status'],'qualified_cases':178,'fresh_commands':len(result['commands']),'retained_suites':26,'fresh_suites':0}),flush=True)
def object_pair(paths):
    first,second=[p.read_bytes() for p in paths];need(first==second,'complete object pair differs')
    need(len(first)>=20 and struct.unpack_from('<H',first)[0]==0x8664 and first[4:8]==b'\0'*4,'actual x64 COFF timestamp')
    return {'paths':[p.relative_to(ROOT).as_posix() for p in paths],'sha256':sha256(first).hexdigest(),'bytes':len(first),'timestamp':0}
if __name__=='__main__':main()
