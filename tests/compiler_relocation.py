"""C026 source-only controls; root must freeze before running this suite."""
from __future__ import annotations

from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import sys
import tempfile
import tomllib
import unittest
from unittest import mock

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'scripts'))
import record_c026 as rc
from campaign_entry import Refused

PIN='63963bbcaf10b6cf01e1df1909239981d4a192a1'
MANIFEST=b'''[package]
name = "musicalqcompiler"
version = "0.1.0"
edition = "2021"
rust-version = "1.90"

[[bin]]
name = "audioc"
path = "src/main.rs"

[dependencies]
musicalqlang = { git = "file:///C:/Users/profe/OneDrive/Desktop/Claude%20Projects/MusicalQLang/Repository", rev = "63963bbcaf10b6cf01e1df1909239981d4a192a1" }

[profile.release]
opt-level = 3
codegen-units = 1
panic = "abort"
'''


def digest(path):return sha256(Path(path).read_bytes()).hexdigest()
def files(home):
    return {p.relative_to(home).as_posix():p.read_bytes() for p in home.rglob('*') if p.is_file()}


class CompilerRelocationControls(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory(prefix='c026-relocation-controls-')
        self.workspace=Path(self.temp.name).resolve()
        self.root_patch=mock.patch.object(rc,'ROOT',self.workspace)
        self.root_patch.start()
        self.compiler=self.workspace/'compiler with spaces'
        self.frontend=self.workspace/'frontend with spaces'
        self.target=self.workspace/'target with spaces'
        for path in [self.compiler,self.frontend,self.target]:path.mkdir()
        self.compiler_id='path+'+self.compiler.as_uri()+'#musicalqcompiler@0.1.0'
        self.frontend_id='path+'+self.frontend.as_uri()+'#musicalqlang@0.1.0'
        self.origin=self.workspace/'original admitted source';self.origin.mkdir()
        for name,data in [('src/a.rs',b'first exact source\n'),('src/b.rs',b'second exact source\n'),('rust-toolchain.toml',b'[toolchain]\nchannel = "1.90.0"\n')]:
            path=self.origin/name;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data)
        self.hashes={name:digest(self.origin/name) for name in files(self.origin)}

    def tearDown(self):
        self.root_patch.stop()
        self.temp.cleanup()

    def metadata(self):
        def targets(folder,rows):
            result=[]
            for name,kind,crate_type,relative in rows:
                path=folder/relative;path.parent.mkdir(parents=True,exist_ok=True)
                if not path.exists():path.write_bytes(b'synthetic source; never compiled\n')
                result.append({'name':name,'kind':[kind],'crate_types':[crate_type],
                               'src_path':str(path),'edition':'2021','doc':True,'doctest':False,'test':True})
            return result
        compiler_targets=targets(self.compiler,[('musicalqcompiler','lib','lib','src/lib.rs'),('audioc','bin','bin','src/main.rs')])
        frontend_targets=targets(self.frontend,[('musicalqlang','lib','lib','src/lib.rs'),('audioc','bin','bin','src/main.rs'),
            ('bench-compare','bin','bin','tools/bench_compare.rs'),('icount','bin','bin','tools/icount.rs'),
            ('audiorun','bin','bin','src/bin/audiorun.rs'),('build-script-build','custom-build','bin','build.rs')])
        (self.compiler/'Cargo.toml').write_bytes(MANIFEST)
        (self.frontend/'Cargo.toml').write_bytes(b'[package]\nname = "musicalqlang"\nversion = "0.1.0"\n')
        dependency={'name':'musicalqlang','source':None,'req':'*','kind':None,'rename':None,
                    'optional':False,'uses_default_features':True,'features':[],'target':None,
                    'registry':None,'path':str(self.frontend)}
        def package(name,identity,folder,targets,dependencies):
            return {'name':name,'id':identity,'version':'0.1.0','edition':'2021','features':{},
                    'source':None,'manifest_path':str(folder/'Cargo.toml'),'targets':targets,'dependencies':dependencies}
        return {'version':1,'packages':[
            package('musicalqcompiler',self.compiler_id,self.compiler,compiler_targets,[dependency]),
            package('musicalqlang',self.frontend_id,self.frontend,frontend_targets,[])],
            'workspace_root':str(self.compiler),'workspace_members':[self.compiler_id],
            'workspace_default_members':[self.compiler_id],'target_directory':str(self.target),
            'resolve':{'root':self.compiler_id,'nodes':[
                {'id':self.compiler_id,'dependencies':[self.frontend_id],'features':[],
                 'deps':[{'name':'musicalqlang','pkg':self.frontend_id,'dep_kinds':[{'kind':None,'target':None}]}]},
                {'id':self.frontend_id,'dependencies':[],'features':[],'deps':[]}]},
            'metadata':None}

    def admit(self,value):
        return rc.admit_metadata(value,self.compiler,self.frontend,self.target)

    def test_manifest_changes_only_dependency_and_workspace(self):
        original=tomllib.loads(MANIFEST.decode())
        generated=rc.alternate_manifest(MANIFEST)
        self.assertIsInstance(generated,bytes)
        actual=tomllib.loads(generated.decode())
        expected=deepcopy(original)
        expected['dependencies']={'musicalqlang':{'path':'../frontend'}}
        expected['workspace']={'members':['.'],'resolver':'2'}
        self.assertEqual(actual,expected)
        self.assertEqual(tomllib.loads(MANIFEST.decode()),original)

    def test_manifest_wrong_pin_refuses(self):
        with self.assertRaises(rc.RelocationError):
            rc.alternate_manifest(MANIFEST.replace(PIN.encode(),b'0'*40))

    def test_manifest_extra_dependency_workspace_or_patch_refuses(self):
        variants=[MANIFEST.replace(b'[dependencies]',b'[dependencies]\nextra = "1"'),
                  MANIFEST+b'\n[workspace]\nmembers = ["."]\n',
                  MANIFEST+b'\n[patch.crates-io]\nextra = { path = "outside" }\n',
                  MANIFEST+b'\n[target.x86_64-pc-windows-msvc.dependencies]\nextra = "1"\n']
        for data in variants:
            with self.subTest(data=data[-60:]),self.assertRaises(rc.RelocationError):
                rc.alternate_manifest(data)

    def test_manifest_malformed_or_duplicate_key_refuses(self):
        for data in [b'{not toml}',MANIFEST.replace(b'edition = "2021"',b'edition = "2021"\nedition = "2021"')]:
            with self.subTest(data=data[:40]),self.assertRaises(rc.RelocationError):
                rc.alternate_manifest(data)

    def test_metadata_exact_two_package_graph_admits(self):
        value=self.metadata();before=deepcopy(value)
        result=self.admit(value)
        self.assertEqual(result['compiler_id'],self.compiler_id)
        self.assertEqual(result['frontend_id'],self.frontend_id)
        self.assertEqual(result['packages'],sorted([self.compiler_id,self.frontend_id]))
        self.assertEqual(result['target_directory'],str(self.target))
        self.assertEqual(value,before)

    def test_metadata_extra_or_git_package_refuses(self):
        baseline=self.metadata()
        variants=[]
        extra=deepcopy(baseline);extra['packages'].append(deepcopy(extra['packages'][1]));extra['packages'][-1]['id']='extra';variants.append(extra)
        git=deepcopy(baseline);git['packages'][1]['source']='git+file:///outside#unapproved';variants.append(git)
        registry=deepcopy(baseline);registry['packages'][1]['source']='registry+https://fixture.invalid/index';variants.append(registry)
        for value in variants:
            with self.subTest(source=value['packages'][-1]['source']),self.assertRaises(rc.RelocationError):self.admit(value)

    def test_metadata_outside_manifest_source_or_target_refuses(self):
        baseline=self.metadata();variants=[]
        for field in ['manifest_path','src_path','target_directory']:
            value=deepcopy(baseline)
            if field=='manifest_path':value['packages'][1][field]=str(self.workspace.parent/'outside/Cargo.toml')
            elif field=='src_path':value['packages'][1]['targets'][0][field]=str(self.workspace.parent/'outside/lib.rs')
            else:value[field]=str(self.workspace.parent/'outside-target')
            variants.append(value)
        for value in variants:
            with self.subTest(value=value['target_directory']),self.assertRaises(rc.RelocationError):self.admit(value)

    def test_metadata_targets_missing_added_or_wrong_kind_refuse(self):
        baseline=self.metadata();variants=[]
        absent=deepcopy(baseline);absent['packages'][1]['targets'].pop();variants.append(absent)
        added=deepcopy(baseline);added['packages'][0]['targets'].append(deepcopy(added['packages'][0]['targets'][0]));variants.append(added)
        kind=deepcopy(baseline);kind['packages'][0]['targets'][0]['kind']=['proc-macro'];variants.append(kind)
        crate=deepcopy(baseline);crate['packages'][1]['targets'][0]['crate_types']=['cdylib'];variants.append(crate)
        for value in variants:
            with self.subTest(targets=len(value['packages'][1]['targets'])),self.assertRaises(rc.RelocationError):self.admit(value)

    def test_metadata_workspace_edges_or_features_refuse(self):
        baseline=self.metadata();variants=[]
        workspace=deepcopy(baseline);workspace['workspace_members'].append(self.frontend_id);variants.append(workspace)
        edge=deepcopy(baseline);edge['resolve']['nodes'][1]['dependencies']=[self.compiler_id];variants.append(edge)
        root=deepcopy(baseline);root['resolve']['root']=self.frontend_id;variants.append(root)
        features=deepcopy(baseline);features['resolve']['nodes'][0]['features']=['unexpected'];variants.append(features)
        for value in variants:
            with self.subTest(root=value['resolve']['root']),self.assertRaises(rc.RelocationError):self.admit(value)

    def test_metadata_dependency_overrides_refuse(self):
        baseline=self.metadata()
        for key,item in [('path',str(self.workspace.parent/'outside')),('optional',True),('features',['extra']),('kind','build'),('source','git+fixture')]:
            value=deepcopy(baseline);value['packages'][0]['dependencies'][0][key]=item
            with self.subTest(key=key),self.assertRaises(rc.RelocationError):self.admit(value)

    def test_environment_retains_only_declared_relevant_inputs(self):
        supplied={'CARGO_HOME':'prior-home','RUSTUP_HOME':'prior-rustup','RUSTC':'prior-rustc',
                  'CARGO_TARGET_DIR':'prior-target','CARGO_BUILD_JOBS':'1',
                  'CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER':'prior-linker',
                  'UNRELATED_FIXTURE_SECRET':'must not enter evidence'}
        actual=rc.check_environment(supplied)
        self.assertEqual(actual,{key:value for key,value in supplied.items() if key!='UNRELATED_FIXTURE_SECRET'})
        self.assertEqual(supplied['UNRELATED_FIXTURE_SECRET'],'must not enter evidence')

    def test_environment_wrappers_flags_and_bootstrap_refuse_even_empty(self):
        for key in ['RUSTC_WRAPPER','RUSTC_WORKSPACE_WRAPPER','RUSTFLAGS','CARGO_ENCODED_RUSTFLAGS','RUSTC_BOOTSTRAP']:
            for value in ['', 'unexpected']:
                with self.subTest(key=key,value=value),self.assertRaises(rc.RelocationError):
                    rc.check_environment({key:value})

    def test_environment_profile_source_runner_or_config_overrides_refuse(self):
        for key in ['CARGO_PROFILE_RELEASE_LTO','CARGO_SOURCE_LOCAL_REPLACE_WITH',
                    'CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER','CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS',
                    'CARGO_BUILD_RUSTFLAGS','CARGO_CONFIG']:
            with self.subTest(key=key),self.assertRaises(rc.RelocationError):rc.check_environment({key:'unexpected'})

    def test_configuration_inventory_refuses_owned_ancestor_configs(self):
        cargo_home=self.workspace/'fresh cargo home';cargo_home.mkdir()
        config=self.compiler/'.cargo/config.toml';config.parent.mkdir();config.write_bytes(b'[build]\nrustflags = ["unexpected"]\n')
        with self.assertRaises(rc.RelocationError) as failure:
            rc.configuration_inventory(self.compiler,cargo_home)
        self.assertEqual(config.read_bytes(),b'[build]\nrustflags = ["unexpected"]\n')
        self.assertIn(str(config),failure.exception.inventory)

    def test_configuration_inventory_refuses_cargo_home_legacy_config(self):
        cargo_home=self.workspace/'fresh cargo home';cargo_home.mkdir()
        config=cargo_home/'config';config.write_bytes(b'[source.crates-io]\nreplace-with = "unexpected"\n')
        with self.assertRaises(rc.RelocationError) as failure:
            rc.configuration_inventory(self.compiler,cargo_home)
        self.assertIn(str(config),failure.exception.inventory)
        self.assertEqual(config.read_bytes(),b'[source.crates-io]\nreplace-with = "unexpected"\n')

    def test_copy_closed_fresh_destination_preserves_exact_bytes(self):
        before=files(self.origin);destination=self.workspace/'fresh copy with spaces'
        result=rc.copy_closed(self.origin,destination,self.hashes)
        self.assertEqual(files(destination),before)
        self.assertEqual(files(self.origin),before)
        self.assertEqual(result['origin'],str(self.origin))
        self.assertEqual(result['destination'],str(destination))
        self.assertEqual(result['files'],{name:{'sha256':self.hashes[name],'bytes':len(raw)} for name,raw in before.items()})

    def test_copy_closed_mutated_extent_or_content_refuses_before_writes(self):
        path=self.origin/'src/a.rs';original=path.read_bytes()
        for changed in [original+b'extra',b'x'*len(original)]:
            path.write_bytes(changed);destination=self.workspace/'must remain absent'
            with mock.patch.object(rc,'write_new',side_effect=AssertionError('copy ran before admission')):
                with self.assertRaises(rc.RelocationError):rc.copy_closed(self.origin,destination,self.hashes)
            self.assertFalse(destination.exists())
            path.write_bytes(original)

    def test_copy_closed_occupied_destination_preserves_bytes(self):
        destination=self.workspace/'occupied copy';destination.mkdir();(destination/'sentinel').write_bytes(b'preserve prior')
        before=files(destination)
        with mock.patch.object(rc,'write_new',side_effect=AssertionError('occupied copy wrote data')):
            with self.assertRaises(rc.RelocationError):rc.copy_closed(self.origin,destination,self.hashes)
        self.assertEqual(files(destination),before)

    def test_copy_closed_traversal_outside_and_alias_destination_refuse(self):
        for destination in [self.workspace/'..'/'escape',self.workspace.parent/'escape',self.workspace]:
            with self.subTest(destination=str(destination)),self.assertRaises(rc.RelocationError):
                rc.copy_closed(self.origin,destination,self.hashes)
        parent=self.workspace/'alias parent';parent.mkdir();destination=parent/'absent'
        resolve=Path.resolve
        def alias(path,*args,**kwargs):
            if path in [parent,destination]:return self.workspace.parent/'outside-alias'
            return resolve(path,*args,**kwargs)
        with mock.patch.object(Path,'resolve',alias),self.assertRaises(rc.RelocationError):
            rc.copy_closed(self.origin,destination,self.hashes)
        self.assertFalse(destination.exists())

    def test_copy_closed_file_extent_bound_refuses(self):
        path=self.origin/'src/oversized.rs';path.write_bytes(b'x'*(4*1024*1024+1))
        mapping={**self.hashes,'src/oversized.rs':digest(path)}
        destination=self.workspace/'oversized destination'
        with self.assertRaises(rc.RelocationError):rc.copy_closed(self.origin,destination,mapping)
        self.assertFalse(destination.exists())

    def test_copy_fault_preserves_partial_and_requires_fresh_recovery(self):
        destination=self.workspace/'failed copy';write=rc.write_new;calls=0
        def fail(path,data):
            nonlocal calls
            calls+=1
            if calls==3:raise OSError('injected owned copy fault')
            write(path,data)
        with mock.patch.object(rc,'write_new',fail),self.assertRaises(rc.RelocationError):
            rc.copy_closed(self.origin,destination,self.hashes)
        self.assertTrue(destination.is_dir());partial=files(destination);self.assertTrue(partial)
        with self.assertRaises(rc.RelocationError):rc.copy_closed(self.origin,destination,self.hashes)
        fresh=self.workspace/'fresh recovery';rc.copy_closed(self.origin,fresh,self.hashes)
        self.assertEqual(files(destination),partial)
        self.assertEqual(files(fresh),files(self.origin))

    def test_source_mutation_during_copy_cannot_return_accepted_copy(self):
        destination=self.workspace/'source race';write=rc.write_new;changed=False
        def mutate(path,data):
            nonlocal changed
            write(path,data)
            if not changed:
                changed=True;original=(self.origin/'src/b.rs').read_bytes()
                (self.origin/'src/b.rs').write_bytes(b'x'*len(original))
        with mock.patch.object(rc,'write_new',mutate),self.assertRaises(rc.RelocationError):
            rc.copy_closed(self.origin,destination,self.hashes)
        self.assertTrue(destination.is_dir())
        self.assertTrue(files(destination))

    def test_tool_identity_change_refuses_before_runner_subprocess(self):
        path=self.workspace/'synthetic cargo.exe';path.write_bytes(b'owned placeholder; never executed')
        tools={'cargo':{'path':str(path),'sha256':digest(path),'version':'synthetic'}}
        self.assertIsNone(rc.check_tools(tools))
        logs=self.workspace/'command logs';logs.mkdir()
        runner=rc.Runner(logs,tools)
        path.write_bytes(b'changed placeholder')
        with self.assertRaises(rc.RelocationError):rc.check_tools(tools)
        with mock.patch.object(rc.subprocess,'run',side_effect=AssertionError('changed tool was invoked')) as child:
            with self.assertRaises(rc.RelocationError):
                runner.run('forbidden',[str(path)],self.workspace,'fixture',{},timeout=1)
        self.assertFalse(child.called)

    def test_concrete_completed_recorder_refuses_before_queries_or_artifacts(self):
        home=self.workspace/'completed';home.mkdir();(home/'validation.json').write_bytes(b'{malformed prior receipt')
        forbidden=self.workspace/'forbidden artifacts';before=files(home)
        with mock.patch.object(rc,'HOME',home),mock.patch.object(rc,'ART',forbidden), \
             mock.patch.object(rc.subprocess,'run',side_effect=AssertionError('child before admission')), \
             mock.patch.object(rc.subprocess,'check_output',side_effect=AssertionError('query before admission')), \
             mock.patch.object(rc.shutil,'which',side_effect=AssertionError('tool lookup before admission')):
            with self.assertRaises(Refused):rc.main()
        self.assertEqual(files(home),before)
        self.assertFalse(forbidden.exists())


def names(suite):
    for test in suite:
        if isinstance(test,unittest.TestSuite):yield from names(test)
        else:yield test.id()


if __name__=='__main__':
    suite=unittest.defaultTestLoader.loadTestsFromTestCase(CompilerRelocationControls)
    control_names=list(names(suite))
    result=unittest.TextTestRunner(verbosity=2,stream=sys.stderr).run(suite)
    report={'schema':1,'status':'C026_RELOCATION_CONTROLS_PASS' if result.wasSuccessful() else 'C026_RELOCATION_CONTROLS_FAIL',
            'tests_run':result.testsRun,'failures':len(result.failures),'errors':len(result.errors),
            'skips':len(result.skipped),'control_names':control_names}
    print(json.dumps(report,sort_keys=True))
    sys.exit(0 if result.wasSuccessful() else 1)
