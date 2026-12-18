"""Root-owned frozen C023 campaign; never changes compiler/defaults or retimes a gate failure."""
import ctypes as C
from ctypes import wintypes as W
from hashlib import sha256
import json
import math
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
from analyze_c023 import analyze, aggregate
from record_allocation_benchmark import fnv, pe_exports, canonical

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT/'docs/development/C023/evidence'
ART = ROOT/'artifacts/development-C023'
PRIOR = ROOT/'docs/development/C022/evidence'
BASE = 'd527bc1d8ec376c5c17245e088496e3aa4bc4f9d'


def digest(path): return sha256(Path(path).read_bytes()).hexdigest()
def relative(path): return Path(path).relative_to(ROOT).as_posix()
def new_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('x', encoding='utf-8', newline='\n') as stream: stream.write(json.dumps(value, indent=2)+'\n')
def hashes(paths): return {relative(p): digest(p) for p in sorted(set(paths))}
def check_hashes(values):
    for name, expected in values.items(): assert digest(ROOT/name) == expected, name
def source_paths():
    old = json.loads((PRIOR/'validation.json').read_text())['source_hashes']
    names = ['examples/interval_benchmark.rs', 'scripts/analyze_c023.py', 'scripts/record_c023.py', 'scripts/validate_c023.py',
             'docs/development/C023/declaration.json', 'docs/development/C023/EXPERIMENT.md', 'docs/development/C023/METHOD_REVIEW.md',
             'docs/development/C023/evidence/independent_reader.py']
    return [ROOT/n for n in list(old)+names]
def historical_paths(): return [p for p in PRIOR.parent.rglob('*') if p.is_file() and '__pycache__' not in p.parts and p.suffix != '.pyc']
def artifact_paths(): return [p for p in ART.rglob('*') if p.is_file() and p.relative_to(ART).parts[0] != 'delivery']


def bind_worker(path):
    raw = json.loads(path.read_text()); home = canonical(path.parent)
    old = json.loads((PRIOR/'validation.json').read_text())['artifact_hashes']
    def saved(record):
        p = canonical(record['path']); assert p.is_relative_to(home)
        data = p.read_bytes(); assert len(data) == record['bytes'] and fnv(data) == record['fnv1a64'], str(p)
        return data
    assert raw['decision'] == 'C023' and raw['case_count'] == len(raw['cases']) == 18
    assert len(raw['modules']) == 3 and len(raw['construction']) == 12
    for id, workload in enumerate(raw['modules']):
        assert workload['id'] == id
        expected_source = ROOT/('examples/gain.aud' if id == 2 else 'docs/development/C013/poly.aud')
        assert saved(workload['source']) == expected_source.read_bytes()
        descriptor = saved(workload['descriptor']); saved(workload['initial_parameters'])
        for module in workload['modules']:
            dll = canonical(module['dll']); name = relative(dll)
            assert name in old and digest(dll) == old[name] and fnv(dll.read_bytes()) == module['dll_fnv1a64']
            assert dll.with_suffix('.descriptor.bin').read_bytes() == descriptor
            exports = pe_exports(dll.read_bytes()); base = int(module['module_base'], 16)
            for field, symbol in [('tick', 'mq_tick_v1'), ('process', 'mq_process_v1'), ('query', 'mq_query_v1')]:
                assert int(module[field+'_rva'], 16) == exports[symbol]
                assert int(module[field+'_pointer'], 16) == base+exports[symbol]
        if id == 2:
            assert workload['modules'][0]['dll'] == workload['modules'][1]['dll']
            assert workload['modules'][0]['process_pointer'] == workload['modules'][1]['process_pointer']
            assert saved(workload['no_eligible_ir']['legacy']) == saved(workload['no_eligible_ir']['first_frame'])
    for case in raw['cases']:
        workload = raw['modules'][case['workload']]
        assert case['callbacks'] * case['frames'] == case['horizon_frames']
        assert case['intervals_per_callback'] == len(case['events'])+1
        assert len(saved(case['input'])) == (case['frames']*4 if case['workload'] == 2 else 0)
        assert len(saved(case['reference_output'])) == case['horizon_frames']*4
        assert len(saved(case['reference_states'])) == case['callbacks']*workload['state_words']*4
        assert len(saved(case['reference_parameters'])) == case['callbacks']*workload['parameter_words']*4
    return raw


def known_build_processes():
    cmd = ['powershell.exe','-NoProfile','-Command', 'Get-Process | Select-Object ProcessName,Id | ConvertTo-Json -Compress']
    result = subprocess.run(cmd, capture_output=True, text=True, timeout=15)
    assert result.returncode == 0, result.stderr
    rows = json.loads(result.stdout); rows = [rows] if isinstance(rows, dict) else rows
    names = {'cargo','rustc','clang','clang++','lld-link','link','cl','ctest','cmake','ninja','msbuild'}
    return [r for r in rows if r['ProcessName'].lower() in names or re.fullmatch(r'.+-[0-9a-f]{16}', r['ProcessName'].lower())]


def quiet_gate():
    report = {'schema':1,'decision':'C023','cpu':2,'intervals':[],'known_build_processes_before':[],'known_build_processes_after':[],
              'status':'INCONCLUSIVE_QUIET','gate_pass':False,'errors':[], 'api_calls':[]}
    query = W.HANDLE()
    try:
        kernel = C.WinDLL('kernel32', use_last_error=True)
        kernel.GetActiveProcessorGroupCount.restype = W.WORD
        report['active_processor_groups'] = kernel.GetActiveProcessorGroupCount()
        assert report['active_processor_groups'] == 1, 'unsupported processor groups'
        kernel.QueryPerformanceFrequency.argtypes = [C.POINTER(C.c_longlong)]
        kernel.QueryPerformanceCounter.argtypes = [C.POINTER(C.c_longlong)]
        freq = C.c_longlong(); assert kernel.QueryPerformanceFrequency(C.byref(freq)) and freq.value > 0
        def qpc():
            value = C.c_longlong(); assert kernel.QueryPerformanceCounter(C.byref(value)); return value.value
        report['qpc_frequency_hz'] = freq.value
        report['known_build_processes_before'] = known_build_processes()
        pdh = C.WinDLL('pdh'); handle_ptr = C.POINTER(W.HANDLE)
        pdh.PdhOpenQueryW.argtypes = [W.LPCWSTR, C.c_size_t, handle_ptr]
        pdh.PdhAddEnglishCounterW.argtypes = [W.HANDLE,W.LPCWSTR,C.c_size_t,handle_ptr]
        pdh.PdhCollectQueryData.argtypes = [W.HANDLE]
        class Value(C.Structure): _fields_ = [('status',W.DWORD),('value',C.c_double)]
        pdh.PdhGetFormattedCounterValue.argtypes = [W.HANDLE,W.DWORD,C.POINTER(W.DWORD),C.POINTER(Value)]
        pdh.PdhCloseQuery.argtypes = [W.HANDLE]
        for name in ['PdhOpenQueryW','PdhAddEnglishCounterW','PdhCollectQueryData','PdhGetFormattedCounterValue','PdhCloseQuery']:
            getattr(pdh,name).restype = W.LONG
        code = pdh.PdhOpenQueryW(None,0,C.byref(query)); report['api_calls'].append({'api':'PdhOpenQueryW','status':code})
        assert code == 0, 'PDH open failure'
        handles = []
        for path in [r'\Processor(_Total)\% Processor Time',r'\Processor(2)\% Processor Time']:
            handle = W.HANDLE(); code = pdh.PdhAddEnglishCounterW(query,path,0,C.byref(handle))
            report['api_calls'].append({'api':'PdhAddEnglishCounterW','path':path,'status':code})
            assert code == 0, path
            handles.append((path,handle))
        code = pdh.PdhCollectQueryData(query); report['api_calls'].append({'api':'PdhCollectQueryData-prime','status':code})
        assert code == 0, 'PDH priming failure'
        previous = qpc(); report['priming_qpc'] = previous
        for index in range(10):
            time.sleep(1); code = pdh.PdhCollectQueryData(query); now = qpc()
            row = {'index':index,'start_qpc':previous,'end_qpc':now,'collect_status':code,'counters':[]}
            report['intervals'].append(row)
            assert code == 0, 'PDH collection failure'
            for path,handle in handles:
                value = Value(); kind = W.DWORD(); status = pdh.PdhGetFormattedCounterValue(handle,0x200,C.byref(kind),C.byref(value))
                row['counters'].append({'path':path,'api_status':status,'counter_status':value.status,'counter_type':kind.value,
                                        'percent':format(value.value,'.17g') if math.isfinite(value.value) else None})
            previous = now
        report['known_build_processes_after'] = known_build_processes()
        good = not report['known_build_processes_before'] and not report['known_build_processes_after']
        for row in report['intervals']:
            good &= row['end_qpc']-row['start_qpc'] >= freq.value
            for value in row['counters']:
                good &= value['api_status'] == 0 and value['counter_status'] in [0,1] and value['percent'] is not None
                if value['percent'] is not None: good &= 0 <= float(value['percent']) < 10
        report['gate_pass'] = bool(good); report['status'] = 'C023_QUIET_GATE_PASS' if good else 'INCONCLUSIVE_QUIET'
    except Exception as error: report['errors'].append(str(error))
    finally:
        if query.value:
            report['close_query_status'] = pdh.PdhCloseQuery(query)
            if report['close_query_status'] != 0: report['gate_pass'] = False; report['status'] = 'INCONCLUSIVE_QUIET'
    return report


def main():
    review = OUT.parent/'INDEPENDENT_REVIEW.md'
    assert 'C023_SOURCE_PROTOCOL_ACCEPTED' in review.read_text(), 'source/protocol review required'
    assert subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip() == BASE
    prior = json.loads((PRIOR/'validation.json').read_text()); check_hashes(prior['source_hashes'])
    tools = dict(prior['tool_hashes'])
    sysroot_query = subprocess.run(['rustc','--print','sysroot'],cwd=ROOT,capture_output=True)
    assert sysroot_query.returncode == 0, sysroot_query.stderr
    sysroot = Path(sysroot_query.stdout.decode().strip())
    for name in ['rustc.exe','cargo.exe']: tools[str(sysroot/'bin'/name)] = digest(sysroot/'bin'/name)
    for name in ['cargo','rustc','powershell.exe']:
        actual = shutil.which(name); assert actual, name
        tools[actual] = digest(actual)
    tools[sys.executable] = digest(sys.executable)
    for name in ['kernel32.dll','pdh.dll']: tools[str(Path('C:/Windows/System32')/name)] = digest(Path('C:/Windows/System32')/name)
    for name,value in tools.items(): assert digest(name) == value, name
    OUT.mkdir(parents=True,exist_ok=True); ART.mkdir(parents=True,exist_ok=True)
    numbers = [int(p.name[8:]) for root in [OUT,ART] for p in root.glob('attempt-*') if p.is_dir() and p.name[8:].isdecimal()]
    number = max(numbers,default=0)+1; attempt = OUT/f'attempt-{number:02}'; art = ART/f'attempt-{number:02}'
    attempt.mkdir(); art.mkdir(); snapshot = attempt/'pre-execution-review.md'; shutil.copyfile(review,snapshot)
    sysroot_log = attempt/'version-sysroot.log'
    with sysroot_log.open('xb') as stream: stream.write(sysroot_query.stdout+sysroot_query.stderr)
    frozen = hashes(source_paths()+[snapshot]); historical = hashes(historical_paths()); archive = {}
    for name,value in frozen.items():
        dest = art/'sources'/name; dest.parent.mkdir(parents=True,exist_ok=True); shutil.copyfile(ROOT/name,dest)
        assert digest(dest) == value; archive[name] = {'path':relative(dest),'sha256':value}
    handoff = art/'incoming-handoff.md'; shutil.copyfile(ROOT/'CODEX HANDOFF.md',handoff)
    new_json(attempt/'pre-execution-hashes.json',frozen)
    new_json(attempt/'pre-execution-tools.json',tools)
    commands = [{'argv':['rustc','--print','sysroot'],'exit_code':0,'log':relative(sysroot_log),'sha256':digest(sysroot_log),'scope':'tool identity query before producing build'}]
    workers = []; quiet = []; analyses = []
    status = 'REJECTED_RETAINED'; executable = art/'compiler/interval_benchmark.exe'
    def command(argv,name,timeout=300):
        log = attempt/(name+'.log')
        try:
            result = subprocess.run([str(x) for x in argv],cwd=ROOT,capture_output=True,timeout=timeout)
        except subprocess.TimeoutExpired as error:
            with log.open('xb') as stream: stream.write((error.stdout or b'')+(error.stderr or b'')+b'\nDECLARED COMMAND TIMEOUT\n')
            commands.append({'argv':[str(x) for x in argv],'exit_code':None,'timed_out':True,'timeout_seconds':timeout,'log':relative(log),'sha256':digest(log)})
            raise
        with log.open('xb') as stream: stream.write(result.stdout+result.stderr)
        row = {'argv':[str(x) for x in argv],'exit_code':result.returncode,'log':relative(log),'sha256':digest(log)}
        commands.append(row); assert result.returncode == 0, name
        return row
    try:
        command([sys.executable,'scripts/validate_c022.py','--historical','--require-independent-review'],'predecessor-validation')
        command([sys.executable,'scripts/analyze_c023.py','--self-test'],'analyzer-controls')
        command(['rustc','--version'],'version-rustc'); command(['cargo','--version'],'version-cargo')
        hardware_script = '[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); @{processors=@(Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors); os=(Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber,OSArchitecture)} | ConvertTo-Json -Depth 4'
        hardware_command = command(['powershell.exe','-NoProfile','-Command',hardware_script],'hardware')
        hardware = json.loads((ROOT/hardware_command['log']).read_text(encoding='utf-8'))
        command(['cargo','build','--release','--offline','--locked','--example','interval_benchmark'],'cargo-build')
        executable.parent.mkdir(); shutil.copyfile(ROOT/'target/release/examples/interval_benchmark.exe',executable)
        verify = art/'verify'
        command([executable,'--out',verify,'--run-index','0','--phase','verify'],'verify')
        bind_worker(verify/'results.json'); workers.append({'phase':'verify','path':relative(verify/'results.json')})
        for index in range(3):
            directory = art/f'run-{index}'; log = attempt/f'measure-{index}.log'
            argv = [str(executable),'--out',str(directory),'--run-index',str(index),'--phase','measure']
            with log.open('xb') as stream:
                process = subprocess.Popen(argv,cwd=ROOT,stdout=stream,stderr=subprocess.STDOUT)
                started = time.monotonic()
                try:
                    while not (directory/'ready.json').exists():
                        assert process.poll() is None, 'measurement preparation failed'
                        assert time.monotonic()-started < 300, 'preparation timeout'
                        time.sleep(.1)
                    ready_bytes = (directory/'ready.json').read_bytes(); ready = json.loads(ready_bytes)
                    assert ready['run_index'] == index and ready['timed_pairs'] == ready['warmup_pairs'] == 0
                    result = quiet_gate(); qp = attempt/f'quiet-{index}.json'; new_json(qp,result)
                    quiet.append({'run_index':index,'path':relative(qp),'sha256':digest(qp),'gate_pass':result['gate_pass']})
                    marker = directory/('go.json' if result['gate_pass'] else 'abort.json')
                    token = f'{{"decision":"C023","run_index":{index},"ready_fnv1a64":"{fnv(ready_bytes)}"}}\n'.encode()
                    temp = directory/'root-marker.tmp'
                    with temp.open('xb') as marker_stream:
                        marker_stream.write(token); marker_stream.flush()
                        import os; os.fsync(marker_stream.fileno())
                    temp.rename(marker)
                    exit_code = process.wait(timeout=305)
                except BaseException as error:
                    if process.poll() is None: process.terminate(); process.wait(timeout=10)
                    stream.flush()
                    commands.append({'argv':argv,'exit_code':process.returncode,'error':str(error),'log':relative(log),'sha256':digest(log)})
                    raise
            commands.append({'argv':argv,'exit_code':exit_code,'log':relative(log),'sha256':digest(log)})
            workers.append({'phase':'measure','run_index':index,'directory':relative(directory)})
            if not result['gate_pass']:
                assert exit_code == 1 and not (directory/'go.json').exists() and not (directory/'results.json').exists()
                aborted = json.loads((directory/'gate-aborted.json').read_text()); assert aborted['timed_pairs'] == aborted['warmup_pairs'] == 0
                bind_worker(directory/'prepared.json'); status = 'INCONCLUSIVE_QUIET'; break
            assert exit_code == 0
            raw = bind_worker(directory/'results.json'); analyses.append(analyze(raw))
        else: status = 'C023_MEASUREMENT_CAMPAIGN_COMPLETE'
        check_hashes(frozen); check_hashes(historical)
        for name,value in tools.items(): assert digest(name) == value, name
        assert digest(ROOT/'CODEX HANDOFF.md') == digest(handoff)
        assert digest(ROOT/'target/release/audioc.exe') == next(iter(prior['executables'].values()))
        new_json(OUT/'validation.json',{'schema':1,'decision':'C023','date':'2026-10-08','status':status,'base_commit':BASE,
                 'source_hashes':frozen,'source_archive':archive,'historical_evidence_hashes':historical,'tool_hashes':tools,'hardware':hardware,'attempt':relative(attempt),
                 'executable':{'path':relative(executable),'sha256':digest(executable)},'incoming_handoff':{'path':relative(handoff),'sha256':digest(handoff)},
                 'commands':commands,'workers':workers,'quiet_gates':quiet,'analyses':analyses,'campaign_decisions':aggregate(analyses),
                 'compiler_changed':False,'default_changed':False,'frontend_revision':prior['frontend_revision'],
                 'performance_measured':bool(analyses),'completed_timing_runs':len(analyses),'completed_pairs':1296*len(analyses),
                 'artifact_hashes':hashes(artifact_paths())})
        new_json(attempt/'status.json',{'status':status,'accepted_producing_source_unchanged':True})
        print(json.dumps({'status':status,'completed_timing_runs':len(analyses),'completed_pairs':1296*len(analyses)}))
    except BaseException as error:
        new_json(attempt/'status.json',{'status':'REJECTED_RETAINED','error':str(error),'commands':commands,'artifact_hashes':hashes(artifact_paths())})
        raise


if __name__ == '__main__': main()
