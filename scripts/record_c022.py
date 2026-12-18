"""Root-owned frozen C022 correctness campaign. No timing or fallback."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from record_c015 import ROOT, digest, relative, hashes, check_hashes, test_groups, write_new, FRONTEND_REVISION
from record_c021 import source_paths as prior_sources, emission_controls, diagnostic_bindings, lifecycle_bindings, analysis_bindings

OUT = ROOT / "docs/development/C022/evidence"
ART = ROOT / "artifacts/development-C022"
PREVIOUS = ROOT / "docs/development/C021/evidence/validation.json"
PREVIOUS_SHA = "069d466be7f8b2ade4ac1c23f0defd5d41f90c78253b9306c687e3c16e2e3af8"
STATUS = "SELECTED_INTERNAL_FIRST_FRAME_DIVISIONS_PASS"
EXPECTED_TESTS = 131


def source_paths():
    paths = prior_sources()
    for name in ["EXPERIMENT.md", "PROPOSAL.md", "LEGALITY_AUDIT.md", "MECHANISM_AUDIT.md", "CONTROLS.md", "ratio-timeline.aud"]:
        paths.append(OUT.parent/name)
    paths.extend(OUT.glob("*.py"))
    return sorted(set(paths))


def historical_paths():
    return [p for n in range(3,22) for p in (ROOT/f"docs/development/C{n:03}/evidence").rglob("*")
            if p.is_file() and "__pycache__" not in p.parts and p.suffix != ".pyc"]


def baseline_paths():
    paths = [p for p in OUT.glob("*") if p.is_file() and (p.name.startswith("baseline-") or p.name.startswith("predecessor-"))]
    receipt = json.loads((OUT/'baseline-decoders.json').read_text(encoding='utf-8'))
    for row in receipt['artifacts']:
        for key in ['listing','stderr']: paths.append(ROOT/row[key])
    return sorted(set(paths))


def binary_controls(previous):
    result = {row["path"]:row["sha256"] for row in previous["legacy_generated_byte_bindings"]}
    for row in previous["analysis_bindings"]:
        name = row["descriptor"]; result[name] = previous["artifact_hashes"][name]
    assert len(result) == 960
    assert sum(name.endswith('.bin') for name in result) == 592 and sum(name.endswith('.dll') for name in result) == 368
    return result


def artifact_paths():
    return [p for p in ART.rglob("*") if p.is_file() and p.relative_to(ART).parts[0] != "delivery"]


def control_reports(root):
    result = []
    for path in sorted((root/"llvm-interval-divisions").rglob("*.json")):
        if path.name in ["llvm.metadata.json", "llvm.build-state.json", "result.json"] or ".musicalq-history" in path.parts: continue
        json.loads(path.read_text(encoding="utf-8"))
        result.append({"path":relative(path),"sha256":digest(path)})
    assert result, "Missing independently authored controls"
    return result


def main():
    assert not (OUT/"validation.json").exists(), "Refusing to overwrite completed C022"
    review = OUT.parent/"INDEPENDENT_REVIEW.md"
    assert "C022_SOURCE_PROTOCOL_ACCEPTED" in review.read_text(encoding="utf-8")
    assert digest(PREVIOUS) == PREVIOUS_SHA
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); check_hashes(previous["artifact_hashes"])
    binaries = binary_controls(previous); emissions = emission_controls(previous)
    number = max([int(p.name[8:]) for base in [OUT,ART] for p in base.glob("attempt-*")
                  if p.is_dir() and p.name[8:].isdigit()]+[0])+1
    attempt = OUT/f"attempt-{number:02}"; art = ART/f"attempt-{number:02}"
    attempt.mkdir(parents=True); art.mkdir(parents=True)
    snapshot = attempt/"pre-execution-review.md"; shutil.copyfile(review,snapshot)
    frozen = hashes(source_paths()+[snapshot]); archive = {}
    for name,value in frozen.items():
        dest = art/"sources"/name; dest.parent.mkdir(parents=True,exist_ok=True); shutil.copyfile(ROOT/name,dest)
        assert digest(dest) == value; archive[name] = {"path":relative(dest),"sha256":value}
    write_new(attempt/"pre-execution-hashes.json",frozen)
    historical = hashes(historical_paths()); baseline = hashes(baseline_paths())
    handoff = art/"incoming-handoff.md"; shutil.copyfile(ROOT/"CODEX HANDOFF.md",handoff)
    env = os.environ.copy(); env["MUSICALQ_TEST_ARTIFACT_ROOT"] = str(art/"regression")
    commands = []; executable = {}; requests = []
    def run(argv,name,expected=0):
        result = subprocess.run([str(x) for x in argv],cwd=ROOT,env=env,capture_output=True,text=True)
        log = attempt/f"{name}.log"
        with log.open('x',encoding='utf-8',newline='\n') as f: f.write(result.stdout+result.stderr)
        commands.append({"argv":[str(x) for x in argv],"exit_code":result.returncode,"expected_exit_code":expected,"log":relative(log),"sha256":digest(log)})
        assert result.returncode == expected, f"Retained unexpected outcome: {relative(log)}"
        print(f"PASS {name}",flush=True); return result
    def bound(path): return {"path":relative(path),"sha256":digest(path)}
    try:
        llvm = Path(os.environ.get("MUSICALQ_LLVM_BIN","C:/Program Files/LLVM/bin"))
        tools = {str(llvm/f"{name}.exe"):digest(llvm/f"{name}.exe") for name in ["clang","lld-link","llvm-objdump","llvm-readobj"]}
        assert tools == previous["tool_hashes"]
        assert all(Path(shutil.which(name)).resolve() == (llvm/f"{name}.exe").resolve() for name in ["clang","lld-link","llvm-objdump","llvm-readobj"])
        versions = {name:run([llvm/f"{name}.exe","--version"],"version-"+name).stdout.strip() for name in ["clang","lld-link"]}
        assert all("22.1.8" in v for v in versions.values())
        write_new(attempt/"pre-execution-tools.json",{"hashes":tools,"versions":versions})
        run([sys.executable,"scripts/validate_c021.py","--historical","--require-independent-review"],"predecessor-validation")
        run(["cargo","build","--release","--offline","--locked","--bin","audioc"],"cargo-build")
        actual = ROOT/"target/release/audioc.exe"; cli = art/"compiler/audioc.exe"; cli.parent.mkdir(); shutil.copyfile(actual,cli)
        executable[relative(cli)] = digest(cli)
        result = run(["cargo","test","--release","--offline","--locked","--all-targets","--","--test-threads=1"],"cargo-tests")
        counts = test_groups(result.stdout+result.stderr); assert sum(counts) == EXPECTED_TESTS,counts
        assert digest(actual) == digest(cli)
        prefix = previous["test_artifact_root"]+"/"; inherited = []; emitted = []
        for expected,mapping in [(binaries,inherited),(emissions,emitted)]:
            for name,value in expected.items():
                path = art/"regression"/name.removeprefix(prefix); assert digest(path) == value,name
                mapping.append({"path":relative(path),"previous_path":name,"sha256":value})
        regression = art/"regression"; diagnostics = diagnostic_bindings(regression); assert len(diagnostics) == 70
        lifecycle = lifecycle_bindings(regression); assert len(lifecycle) == 391
        analyses = analysis_bindings(regression); controls = control_reports(regression)
        machine = []; machine_dir = attempt/"machine"; machine_dir.mkdir()
        for obj in sorted((regression/"llvm-interval-divisions").rglob("llvm.obj")):
            base = obj.with_suffix(''); metadata = json.loads(base.with_suffix('.metadata.json').read_text())
            assert metadata['backend'] == 'llvm' and metadata['fallback'] is False
            dll = base.with_suffix('.dll'); assert dll.is_file()
            plan = obj.parent/'plan.txt'
            while not plan.exists():
                assert plan.parent != regression; plan = plan.parent.parent/'plan.txt'
            index = len(machine); lists = {}
            for kind,path in [('object',obj),('dll',dll)]:
                result = run([llvm/'llvm-objdump.exe','-d','--x86-asm-syntax=intel',path],f"decode-{index:02}-{kind}")
                listing = machine_dir/f"{index:02}-{kind}.txt"
                with listing.open('x',encoding='utf-8',newline='\n') as f: f.write(result.stdout)
                lists[kind] = bound(listing)
            machine.append({'case':obj.parent.relative_to(regression/'llvm-interval-divisions').as_posix(),
                'policy':metadata.get('llvm_interval_divisions','legacy'),'literal_policy':metadata.get('llvm_literals','legacy'),
                'optimization':metadata['llvm_opt'],'plan_path':relative(plan),'object':bound(obj),'dll':bound(dll),
                'object_listing':lists['object'],'listing':lists['dll'],'loaded':True})
        assert len(machine) == 20 and sum(row['policy']=='first-frame' for row in machine) == 10
        source = OUT.parent/'ratio-timeline.aud'
        for name,policy in [('render-legacy','legacy'),('render-first-frame','first-frame')]:
            directory = art/'cli'/name; input_path = art/'cli'/f'{name}.aud'; input_path.parent.mkdir(exist_ok=True); shutil.copyfile(source,input_path)
            index = len(commands); run([cli,'render',input_path,'--out',directory,'--backend','llvm','--llvm-opt','3','--llvm-literals','interned','--llvm-interval-divisions',policy,'--seconds','0.005'],f'cli-{name}')
            requests.append({'name':name,'command_index':index,'input':bound(input_path),'out_directory':relative(directory),'expected_exit_code':0,'wav':bound(directory/'llvm.wav')})
        assert requests[0]['wav']['sha256'] == requests[1]['wav']['sha256']
        cases = [('invalid-backend','build',['--backend','native']),('invalid-public','build',['--abi','public']),
                 ('invalid-command','analyze',[]),('invalid-tick-render','render',['--kernel','tick']),
                 ('invalid-policy','build',['--llvm-interval-divisions','bogus'])]
        for name,command,flags in cases:
            absent = art/'cli'/f'{name}.aud'; directory = art/'cli-output-must-not-exist'/name
            assert not absent.exists() and not directory.exists()
            tail = [] if name=='invalid-policy' else ['--llvm-interval-divisions','first-frame']
            index = len(commands); result = run([cli,command,absent,'--out',directory,*flags,*tail],f'cli-{name}',1)
            assert not directory.exists() and not result.stdout and result.stderr.startswith('error:') and str(absent) not in result.stderr
            requests.append({'name':name,'command_index':index,'input':None,'out_directory':relative(directory),'expected_exit_code':1,'wav':None})
        check_hashes(frozen); check_hashes(historical); check_hashes(baseline); check_hashes(executable)
        assert hashes(source_paths()+[snapshot]) == frozen and digest(ROOT/'CODEX HANDOFF.md') == digest(handoff)
        assert digest(actual) == digest(cli) and all(digest(Path(n)) == v for n,v in tools.items())
        record={'schema':1,'decision':'C022','date':'2026-10-08','status':STATUS,
            'base_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
            'source_hashes':frozen,'source_archive':archive,'historical_evidence_hashes':historical,'baseline_input_hashes':baseline,
            'incoming_handoff':bound(handoff),'attempt':relative(attempt),'predecessor':bound(PREVIOUS),'test_artifact_root':relative(regression),
            'release_tests_total':EXPECTED_TESTS,'release_test_group_counts':counts,'legacy_generated_byte_bindings':inherited,
            'unchanged_public_emission_bindings':emitted,'diagnostic_bindings':diagnostics,'lifecycle_bindings':lifecycle,
            'analysis_bindings':analyses,'control_reports':controls,'machine_cases':machine,'cli_requests':requests,
            'commands':commands,'executables':executable,'tool_hashes':tools,'tool_versions':versions,'frontend_revision':FRONTEND_REVISION,
            'plan_modified':False,'default_changed':False,'admission_changed':False,'fallback':False,'candidate_default_off':True,
            'audio_runtime_performance_measured':False,'compile_time_measured':False,'artifact_hashes':hashes(artifact_paths())}
        write_new(OUT/'validation.json',record); write_new(attempt/'status.json',{'status':STATUS})
        print(json.dumps({'status':STATUS,'tests':EXPECTED_TESTS,'inherited_equal':len(inherited),'emissions':len(emitted),'machine_cases':len(machine),'control_reports':len(controls),'cli_requests':len(requests)}),flush=True)
    except Exception as error:
        write_new(attempt/'status.json',{'status':'REJECTED_RETAINED','error':str(error),'commands':commands,
            'source_hashes':frozen,'source_archive':archive,'retained_artifacts':hashes(p for p in art.rglob('*') if p.is_file())})
        raise


if __name__ == '__main__': main()
