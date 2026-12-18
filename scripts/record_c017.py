"""One frozen C017 campaign. All generating execution is root-owned."""
import ctypes
from collections import Counter
from datetime import datetime, timezone
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import shutil
import struct
import subprocess
import sys
import time

from record_c015 import ROOT, digest, relative, hashes, check_hashes, test_groups, write_new, FRONTEND_REVISION

OUT = ROOT / "docs/development/C017/evidence"
ART = ROOT / "artifacts/development-C017"
PREVIOUS = ROOT / "docs/development/C016/evidence/validation.json"
PREVIOUS_SHA = "56718b885d274bb3fdf5824234b263ba456562a5cc647c3da8bfc12403fb505c"
CLANG = Path(os.environ.get("MUSICALQ_LLVM_BIN", "C:/Program Files/LLVM/bin")) / "clang.exe"
LLD = CLANG.with_name("lld-link.exe")
COMMON = ["--target=x86_64-pc-windows-msvc", "-march=x86-64", "-ffp-contract=off", "-O3", "-x", "ir"]
STATUS = "SELECTED_TICK_NOIMPLICITFLOAT_PASS"


def source_paths():
    paths = [ROOT/name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml",
        "docs/development/C017/EXPERIMENT.md", "docs/development/C017/CONTRACT_AUDIT.md",
        "docs/development/C017/research-sources.json",
        "docs/development/C017/held-out.md", "docs/development/C013/poly.aud", "docs/development/C014/held-out.aud"]]
    for directory, patterns in [("src", ["*.rs"]), ("tests", ["*.rs"]), ("examples", ["*.rs", "*.aud"]), ("scripts", ["*.py", "*.ps1"])]:
        for pattern in patterns: paths.extend((ROOT/directory).rglob(pattern))
    for pattern in ["C*/held-out*.aud", "C*/held-out*.json"]:
        paths.extend((ROOT/"docs/development").glob(pattern))
    return sorted(set(paths))


def historical_paths():
    return [p for number in range(3,17) for p in (ROOT/f"docs/development/C{number:03}/evidence").rglob("*")
        if p.is_file() and "__pycache__" not in p.parts and p.suffix != ".pyc"]


def normalized_object(path):
    data = path.read_bytes()
    assert len(data) >= 20 and struct.unpack_from("<H", data)[0] == 0x8664
    assert struct.unpack_from("<H", data, 16)[0] == 0, "Only standard COFF accepted"
    count = struct.unpack_from("<H",data,2)[0]
    table_end = 20+count*40
    assert count > 0 and table_end <= len(data)
    symbols, number = struct.unpack_from("<II",data,8)
    string_start = symbols+number*18
    assert symbols >= table_end and string_start+4 <= len(data)
    string_size = struct.unpack_from("<I",data,string_start)[0]
    assert string_size >= 4 and string_start+string_size <= len(data)
    def long_name(offset):
        assert 4 <= offset < string_size
        assert data.find(b"\0",string_start+offset,string_start+string_size) >= 0
    primary = set(); index = 0
    while index < number:
        primary.add(index); location = symbols+index*18
        if data[location:location+4] == b"\0"*4:
            long_name(struct.unpack_from("<I",data,location+4)[0])
        aux = data[location+17]; assert index+aux < number
        index += aux+1
    assert index == number
    for section in range(count):
        location = 20+section*40; name = data[location:location+8].rstrip(b"\0")
        if name.startswith(b"/"): long_name(int(name[1:]))
        size,raw,relocs,lines,nreloc,nline,flags = struct.unpack_from("<IIIIHHI",data,location+16)
        assert not flags & 0x01000000, "Extended relocation counts outside this bounded reader"
        if size:
            if raw: assert table_end <= raw and raw+size <= len(data)
            else: assert flags & 0x80, "Only uninitialized sections may lack raw bytes"
        if nline: assert table_end <= lines and lines+nline*6 <= len(data)
        if nreloc:
            assert table_end <= relocs and relocs+nreloc*10 <= len(data)
            for relocation in range(nreloc):
                address,symbol,kind = struct.unpack_from("<IIH",data,relocs+relocation*10)
                assert symbol in primary and address < size and kind <= 16
    return data[:4] + b"\0"*4 + data[8:]


def classify(rows):
    result = []
    for case in ["short", "poly8", "poly16"]:
        for stage in ["object", "optimized-ir"]:
            pairs = []
            for stratum in [0,1]:
                for round_number in range(3):
                    group = [r for r in rows if r["case"] == case and r["stage"] == stage and
                        r["stratum"] == stratum and r["round"] == round_number and r["measured"]]
                    aa = sorted((r for r in group if r["kind"] == "AA"), key=lambda r:r["position"])
                    pair = [r for r in group if r["kind"] == "AB"]
                    assert len(aa) == len(pair) == 2 and [r["policy"] for r in aa] == [False,False]
                    control = next(r for r in pair if not r["policy"]); candidate = next(r for r in pair if r["policy"])
                    clock = all(r["duration_ns"] >= 100_000_000 for r in group)
                    aa_ratio = aa[1]["duration_ns"]/aa[0]["duration_ns"]
                    ratio = candidate["duration_ns"]/control["duration_ns"]
                    pairs.append({"stratum":stratum,"round":round_number,"aa_ratio":aa_ratio,"ratio":ratio,
                        "clock_pass":clock,"control_pass":0.9 <= aa_ratio <= 1.1,"benefit_pass":ratio < 0.9})
            assert len(pairs) == 6
            result.append({"case":case,"stage":stage,"pairs":pairs,
                "admitted_benefit":all(p[k] for p in pairs for k in ["clock_pass","control_pass","benefit_pass"])})
    return result


class Affinity:
    def __init__(self):
        assert os.name == "nt"
        self.k = ctypes.WinDLL("kernel32", use_last_error=True)
        self.k.GetCurrentProcess.restype = ctypes.c_void_p
        self.k.GetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_size_t), ctypes.POINTER(ctypes.c_size_t)]
        self.k.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
        self.handle = self.k.GetCurrentProcess()
        self.original, self.system = self.get()
        self.mask = 1 << 2
        assert self.original & self.mask and self.system & self.mask, "Declared processor unavailable"
        self.receipt = {"logical_processor":2,"original_mask":self.original,"system_mask":self.system,"applied_mask":self.mask}
    def get(self):
        process, system = ctypes.c_size_t(), ctypes.c_size_t()
        assert self.k.GetProcessAffinityMask(self.handle, ctypes.byref(process), ctypes.byref(system)), ctypes.get_last_error()
        return process.value, system.value
    def set(self, mask):
        assert self.k.SetProcessAffinityMask(self.handle, mask), ctypes.get_last_error()
        assert self.get()[0] == mask
    def __enter__(self): self.set(self.mask); return self
    def __exit__(self, *args):
        self.set(self.original); self.receipt["restored_mask"] = self.get()[0]


def main():
    assert not (OUT/"validation.json").exists(), "Refusing to overwrite completed C017"
    review = ROOT/"docs/development/C017/INDEPENDENT_REVIEW.md"
    assert "C017_SOURCE_PROTOCOL_ACCEPTED" in review.read_text(encoding="utf-8")
    previous = json.loads(PREVIOUS.read_text(encoding="utf-8")); assert digest(PREVIOUS) == PREVIOUS_SHA
    research = json.loads((ROOT/"docs/development/C017/research-sources.json").read_text(encoding="utf-8"))
    check_hashes({f["path"]:f["sha256"] for f in research["files"]})
    check_hashes(previous["artifact_hashes"])
    number = max([int(p.name[8:]) for base in [OUT,ART] for p in base.glob("attempt-*")] + [0])+1
    attempt = OUT/f"attempt-{number:02}"; art = ART/f"attempt-{number:02}"
    attempt.mkdir(parents=True); art.mkdir(parents=True)
    snapshot = attempt/"pre-execution-review.md"; shutil.copyfile(review,snapshot)
    frozen = hashes(source_paths()+[snapshot]); archive = {}
    for name, value in frozen.items():
        target = art/"sources"/name; target.parent.mkdir(parents=True, exist_ok=True); shutil.copyfile(ROOT/name,target)
        assert digest(target) == value; archive[name] = {"path":relative(target),"sha256":value}
    write_new(attempt/"pre-execution-hashes.json", frozen)
    historical = hashes(historical_paths())
    handoff = art/"incoming-handoff.md"; shutil.copyfile(ROOT/"CODEX HANDOFF.md", handoff)
    env = os.environ.copy(); env["MUSICALQ_TEST_ARTIFACT_ROOT"] = str(art/"regression")
    commands = []; rows = []; profiles = []; executable = None
    def run(command, name):
        result = subprocess.run([str(x) for x in command], cwd=ROOT, env=env, capture_output=True, text=True)
        log = attempt/f"{name}.log"; log.write_text(result.stdout+result.stderr, encoding="utf-8")
        stdout = attempt/f"{name}.stdout.log"; stderr = attempt/f"{name}.stderr.log"
        stdout.write_text(result.stdout,encoding="utf-8"); stderr.write_text(result.stderr,encoding="utf-8")
        commands.append({"argv":[str(x) for x in command],"exit_code":result.returncode,"log":relative(log),"sha256":digest(log),
            "stdout":relative(stdout),"stdout_sha256":digest(stdout),"stderr":relative(stderr),"stderr_sha256":digest(stderr)})
        assert result.returncode == 0, f"Retained failed command {relative(log)}"
        print(f"PASS {name}", flush=True); return result.stdout+result.stderr
    try:
        run([sys.executable,"scripts/validate_c016.py","--historical","--require-machine-audit"],"predecessor-validation")
        run(["cargo","build","--release","--offline","--locked","--bin","audioc","--example","tick_compile_inputs"],"cargo-build")
        for name, src in [("audioc", ROOT/"target/release/audioc.exe"),("tick_compile_inputs",ROOT/"target/release/examples/tick_compile_inputs.exe")]:
            target = art/f"compiler/{name}.exe"; target.parent.mkdir(parents=True, exist_ok=True); shutil.copyfile(src,target)
        executable = {name:digest(path) for name,path in [(relative(art/"compiler/audioc.exe"),art/"compiler/audioc.exe"),
            (relative(art/"compiler/tick_compile_inputs.exe"),art/"compiler/tick_compile_inputs.exe")]}
        output = run(["cargo","test","--release","--offline","--locked","--all-targets","--","--test-threads=1"],"cargo-tests")
        counts = test_groups(output); assert sum(counts) == 106, counts
        prefix = previous["test_artifact_root"]+"/"; legacy = []
        expected = {name:value for name,value in previous["artifact_hashes"].items() if name.startswith(prefix) and Path(name).suffix in [".bin",".dll"]}
        assert Counter(Path(n).suffix for n in expected) == {".bin":552,".dll":341}
        for name,value in expected.items():
            path = art/"regression"/name.removeprefix(prefix); assert digest(path) == value, name
            legacy.append({"path":relative(path),"previous_path":name,"sha256":value})
        run([art/"compiler/tick_compile_inputs.exe", art/"inputs"],"prepare-timing-inputs")
        for case in ["short","poly8","poly16"]:
            directory = art/"inputs"/case
            a,b = [(directory/f"{label}.ll").read_text(encoding="utf-8") for label in ["off","on"]]
            assert b.count(" noimplicitfloat") == 1 and b.replace(" noimplicitfloat", "") == a
        versions = {name:subprocess.check_output([str(path),"--version"],cwd=ROOT,env=env,text=True).strip()
            for name,path in [("rustc","rustc"),("cargo","cargo"),("clang",CLANG),("lld-link",LLD)]}
        assert all("22.1.8" in versions[n] for n in ["clang","lld-link"]) and all("1.90.0" in versions[n] for n in ["rustc","cargo"])
        tools = {str(path):digest(path) for path in [CLANG,LLD]}
        timer = time.get_clock_info("perf_counter")
        affinity = Affinity()
        with affinity:
            for stratum,cases in [(0,["short","poly8","poly16"]),(1,["poly16","poly8","short"])]:
                for case in cases:
                    directory = art/"timing"/case; directory.mkdir(parents=True,exist_ok=True)
                    for stage in ["object","optimized-ir"]:
                        source = directory/"current.ll"; target = directory/("current.obj" if stage == "object" else "current.optimized.ll")
                        argv = [str(CLANG)]+COMMON+(["-c"] if stage == "object" else ["-S","-emit-llvm"])+[str(source),"-o",str(target)]
                        schedule = [("warmup",-1,[False,True] if stratum == 0 else [True,False])]
                        for round_number in range(3):
                            schedule.append(("AA",round_number,[False,False]))
                            forward = (round_number%2 == 0) == (stratum == 0)
                            schedule.append(("AB",round_number,[False,True] if forward else [True,False]))
                        for kind,round_number,policies in schedule:
                            for position,enabled in enumerate(policies):
                                label = "on" if enabled else "off"
                                shutil.copyfile(art/"inputs"/case/f"{label}.ll",source)
                                if target.exists(): target.unlink()
                                assert affinity.get()[0] == affinity.mask
                                start = time.perf_counter_ns()
                                result = subprocess.run(argv,cwd=ROOT,env=env,capture_output=True)
                                end = time.perf_counter_ns()
                                retained = directory/f"s{stratum}-{stage}-{kind}-r{round_number}-p{position}"
                                log = retained.with_suffix(".log"); log.write_bytes(result.stdout+result.stderr)
                                stdout = retained.with_suffix(".stdout.log"); stderr = retained.with_suffix(".stderr.log")
                                stdout.write_bytes(result.stdout); stderr.write_bytes(result.stderr)
                                row = {"case":case,"stage":stage,"stratum":stratum,"kind":kind,"round":round_number,"position":position,
                                    "policy":enabled,"measured":kind != "warmup","argv":argv,"start_ns":start,"end_ns":end,"duration_ns":end-start,
                                    "exit_code":result.returncode,"input_sha256":digest(source),"log":relative(log),"log_sha256":digest(log),
                                    "stdout":relative(stdout),"stdout_sha256":digest(stdout),"stderr":relative(stderr),"stderr_sha256":digest(stderr),
                                    "affinity_mask":affinity.get()[0],"utc_completed":datetime.now(timezone.utc).isoformat()}
                                rows.append(row)
                                if target.exists():
                                    copied = retained.with_suffix(".obj" if stage == "object" else ".ll"); shutil.copyfile(target,copied)
                                    row.update({"output":relative(copied),"output_sha256":digest(copied)})
                                    if stage == "object": row["normalized_coff_sha256"] = sha256(normalized_object(copied)).hexdigest()
                                write_new(retained.with_suffix(".json"),row)
                                assert result.returncode == 0, f"Retained failed timing command {relative(log)}"
                        print(f"PASS timing stratum={stratum} {case} {stage}", flush=True)
            directory = art/"profiles"; directory.mkdir()
            for label in ["off","on"]:
                source = directory/"current.ll"; target = directory/"current.obj"
                shutil.copyfile(art/"inputs/poly16"/f"tick-{label}.ll",source)
                if target.exists(): target.unlink()
                argv = [str(CLANG)]+COMMON+["-ftime-report","-c",str(source),"-o",str(target)]
                run(argv,f"profile-{label}")
                copied = directory/f"tick-{label}.obj"; shutil.copyfile(target,copied)
                profiles.append({"policy":label,"object":relative(copied),"sha256":digest(copied),
                    "normalized_coff_sha256":sha256(normalized_object(copied)).hexdigest(),
                    "input_sha256":digest(source),"argv":argv,"affinity_mask":affinity.get()[0]})
        assert len(rows) == 168 and sum(r["measured"] for r in rows) == 144
        for case in ["short","poly8","poly16"]:
            assert len({r["normalized_coff_sha256"] for r in rows if r["case"] == case and r["stage"] == "object"}) == 1
        assert profiles[0]["normalized_coff_sha256"] == profiles[1]["normalized_coff_sha256"]
        check_hashes(frozen); check_hashes(historical); check_hashes(executable)
        assert hashes(source_paths()+[snapshot]) == frozen and digest(ROOT/"CODEX HANDOFF.md") == digest(handoff)
        record = {"schema":1,"decision":"C017","date":"2026-10-07","status":STATUS,"base_commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),
            "source_hashes":frozen,"source_archive":archive,"historical_evidence_hashes":historical,"incoming_handoff":{"path":relative(handoff),"sha256":digest(handoff)},
            "predecessor":{"path":relative(PREVIOUS),"sha256":PREVIOUS_SHA},"attempt":relative(attempt),"test_artifact_root":relative(art/"regression"),
            "release_tests_total":106,"release_test_group_counts":counts,"legacy_generated_byte_bindings":legacy,"commands":commands,"executables":executable,
            "tool_versions":versions,"tool_hashes":tools,"platform":platform.platform(),"architecture":platform.machine(),"frontend_revision":FRONTEND_REVISION,
            "timer":{"implementation":timer.implementation,"resolution_seconds":timer.resolution,"monotonic":timer.monotonic},"affinity":affinity.receipt,
            "cache_policy":"warmup-conditioned, no cache clearing; hardware/cache residency not established",
            "timing_invocations":rows,"classifications":classify(rows),"isolated_tick_profiles":profiles,
            "research_sources":research,"artifact_hashes":hashes(p for p in ART.rglob("*") if p.is_file() and p.relative_to(ART).parts[0] != "delivery"),"audio_runtime_performance_measured":False,
            "default_changed":False,"scope":"Selected opt-in compile stages, finite numerical tests, complete normalized COFF equivalence; no callback or universal compiler speed claim"}
        write_new(OUT/"validation.json",record); write_new(attempt/"status.json",{"status":STATUS})
        print(json.dumps({"status":STATUS,"tests":106,"legacy_equal":len(legacy),"timing_calls":len(rows),
            "classifications":[{k:c[k] for k in ["case","stage","admitted_benefit"]} for c in record["classifications"]]},indent=2),flush=True)
    except Exception as error:
        write_new(attempt/"status.json",{"status":"REJECTED_RETAINED","error":str(error),"commands":commands,
            "source_hashes":frozen,"source_archive":archive,"timing_invocations":rows,"profiles":profiles,
            "retained_artifacts":hashes(p for p in art.rglob("*") if p.is_file())})
        raise


if __name__ == "__main__": main()
