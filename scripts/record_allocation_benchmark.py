from hashlib import sha256
import json
from pathlib import Path
import platform
import subprocess
import struct
import time

from analyze_allocation_benchmark import analyze, analyze_runs

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "docs/development/C006/evidence"
ARTIFACTS = ROOT / "artifacts/development-C006"
DECLARATION = ROOT / "docs/development/C006/declaration.json"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def relative(path):
    return path.relative_to(ROOT).as_posix()


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8", newline="\n")


def run(command, filename, timeout=300):
    started = time.perf_counter()
    arguments = [str(value) for value in command]
    log_path = OUT / filename
    try:
        result = subprocess.run(arguments, cwd=ROOT, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired as error:
        decode = lambda value: value.decode("utf-8", errors="replace") if isinstance(value, bytes) else (value or "")
        output = decode(error.stdout) + decode(error.stderr)
        log_path.write_text(output + "\nDECLARED WALL LIMIT REACHED\n", encoding="utf-8", newline="\n")
        raise RuntimeError(f"Wall limit reached; retained {relative(log_path)}") from error
    log_path.write_text(result.stdout + result.stderr, encoding="utf-8", newline="\n")
    require(result.returncode == 0, f"Command failed ({result.returncode}); retained {relative(log_path)}\n{result.stdout}{result.stderr}")
    return {"command": arguments, "exit_code": result.returncode,
            "wall_seconds": time.perf_counter() - started, "log": relative(log_path), "log_sha256": digest(log_path)}


def preserved_evidence():
    return {relative(path): digest(path) for decision in ["C003", "C004", "C005"]
            for path in sorted((ROOT / f"docs/development/{decision}/evidence").rglob("*")) if path.is_file()}


def source_paths():
    paths = [ROOT / name for name in ["Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "scripts/env.ps1",
             "docs/development/C006/EXPERIMENT.md", "docs/development/C006/declaration.json",
             "examples/allocation_benchmark.rs", "docs/development/C005/held-out.aud", "docs/development/C005/held-out.json",
             "scripts/analyze_allocation_benchmark.py", "scripts/record_allocation_benchmark.py",
             "scripts/validate_allocation_benchmark.py", "scripts/evidence_integrity.py",
             "scripts/validate_development.py", "scripts/validate_batch_validation.py", "scripts/validate_allocation_validation.py"]]
    paths += list((ROOT / "src").rglob("*.rs")) + list((ROOT / "tests").rglob("*.rs")) + list((ROOT / "examples").glob("*.aud"))
    return sorted(set(paths))


def check_hashes(hashes):
    for name, expected in hashes.items():
        require((ROOT / name).is_file() and digest(ROOT / name) == expected, f"Frozen bytes changed: {name}")


def fnv(data):
    value = 0xcbf29ce484222325
    for byte in data:
        value = ((value ^ byte) * 0x100000001b3) & 0xffffffffffffffff
    return f"{value:016x}"


def canonical(path):
    value = str(Path(path).resolve(strict=True))
    if value.startswith("\\\\?\\"):
        value = value[4:]
    return Path(value)


def pe_exports(data):
    def read(fmt, offset):
        require(offset >= 0 and offset + struct.calcsize(fmt) <= len(data), "Truncated PE field")
        return struct.unpack_from(fmt, data, offset)[0]
    require(data[:2] == b"MZ", "Missing DLL DOS header")
    pe = read("<I", 0x3c)
    require(data[pe:pe + 4] == b"PE\0\0" and read("<H", pe + 4) == 0x8664, "DLL is not PE x64")
    section_count, optional_size = read("<H", pe + 6), read("<H", pe + 20)
    optional = pe + 24
    require(read("<H", optional) == 0x20b and optional_size >= 120 and 0 < section_count <= 96, "Unsupported PE optional header")
    export_rva, export_size = read("<I", optional + 112), read("<I", optional + 116)
    sections = []
    for index in range(section_count):
        offset = optional + optional_size + index * 40
        sections.append((read("<I", offset + 12), read("<I", offset + 16), read("<I", offset + 20)))
    def file_offset(rva, size=1):
        for start, raw_size, raw_offset in sections:
            if start <= rva and rva + size <= start + raw_size:
                value = raw_offset + rva - start
                require(value + size <= len(data), "PE section exceeds DLL bytes")
                return value
        raise RuntimeError("PE RVA is not backed by a retained section")
    directory = file_offset(export_rva, 40)
    functions, names = read("<I", directory + 20), read("<I", directory + 24)
    require(functions == names == 3, "Unexpected DLL export count")
    function_table = file_offset(read("<I", directory + 28), functions * 4)
    name_table = file_offset(read("<I", directory + 32), names * 4)
    ordinal_table = file_offset(read("<I", directory + 36), names * 2)
    result = {}
    for index in range(names):
        name_offset = file_offset(read("<I", name_table + index * 4))
        terminator = data.find(b"\0", name_offset, min(len(data), name_offset + 128))
        require(terminator > name_offset, "Invalid PE export name")
        name = data[name_offset:terminator].decode("ascii")
        ordinal = read("<H", ordinal_table + index * 2)
        require(ordinal < functions and name not in result, "Invalid PE export ordinal/name")
        rva = read("<I", function_table + ordinal * 4)
        require(not export_rva <= rva < export_rva + export_size, "Forwarded kernel export")
        file_offset(rva)
        result[name] = rva
    require(set(result) == {"mq_tick_v1", "mq_process_v1", "mq_query_v1"}, "Unexpected PE exports")
    return result


def bind_raw_files(raw_path):
    raw = json.loads(raw_path.read_text(encoding="utf-8"))
    run_root = canonical(raw_path.parent)
    source_paths = {name: ROOT / f"examples/{name}.aud" for name in ["gain", "decay", "recurrence", "pressure"]}
    source_paths["held-out"] = ROOT / "docs/development/C005/held-out.aud"
    def retained(name):
        path = canonical(name)
        require(path.is_file() and path.is_relative_to(run_root), "Raw identity references a file outside its declared run")
        return path
    def bind(path, expected):
        data = path.read_bytes()
        require(fnv(data) == expected, f"Raw fingerprint differs from retained bytes: {relative(path)}")
        return data
    result = []
    for case in raw["cases"]:
        source = retained(case["source_path"])
        require(bind(source, case["source_fnv1a64"]) == source_paths[case["workload"]].read_bytes(), "Copied workload source differs")
        descriptor = retained(case["plan_descriptor_path"])
        descriptor_bytes = bind(descriptor, case["plan_descriptor_fnv1a64"])
        input_path = retained(case["input_path"])
        input_data = bind(input_path, case["input_fnv1a64"])
        require(len(input_data) == (case["frames"] * 4 if case["has_input"] else 0), "Incorrect saved input extent")
        exports = {}
        for module in case["backend_modules"]:
            dll = retained(module["dll"])
            dll_bytes = bind(dll, module["dll_fnv1a64"])
            require(bind(retained(dll.with_suffix(".descriptor.bin")), module["descriptor_fnv1a64"]) == descriptor_bytes, "Backend descriptor bytes differ")
            rvas = pe_exports(dll_bytes)
            for field, symbol in [("tick", "mq_tick_v1"), ("process", "mq_process_v1"), ("query", "mq_query_v1")]:
                require(int(module[f"{field}_rva"], 16) == rvas[symbol], "Raw entry RVA differs from actual PE export table")
            exports[module["backend"]] = rvas
        reference = retained(case["reference_output_path"])
        values = reference.read_bytes()
        require(len(values) == case["horizon_frames"] * 4, "Incorrect full reference extent")
        require(fnv(values[-case["frames"] * 4:]) == case["expected_last_output_fnv1a64"], "Last reference fingerprint differs")
        words = [item[0] for item in struct.iter_unpack("<I", values)]
        require(all(word & 0x7f800000 != 0x7f800000 for word in words), "Nonfinite retained reference output")
        states_path = retained(case["reference_states_path"])
        states = json.loads(states_path.read_text(encoding="utf-8"))
        state_words = case["backend_modules"][0]["state_words"]
        require(len(states) == case["callbacks_per_batch"] and all(len(state) == state_words for state in states), "Incorrect retained callback-state extent")
        require(states[-1] == case["expected_final_state_bits"], "Retained final-state witness differs")
        state_bits = [int(word, 16) for state in states for word in state]
        require(all(0 <= word <= 0xffffffff and word & 0x7f800000 != 0x7f800000 for word in state_bits), "Invalid/nonfinite retained reference state")
        if case["workload"] == "decay":
            require(all(0 < (word & 0x7f800000) < 0x7f800000 for word in words + state_bits), "Retained decay trajectory became nonnormal")
        result.append({"case_id": case["case_id"], "source_sha256": digest(source), "descriptor_sha256": digest(descriptor),
                       "input_sha256": digest(input_path), "reference_output_sha256": digest(reference),
                       "reference_states_sha256": digest(states_path), "actual_pe_export_rvas": exports})
    return result


def stable_artifacts(declaration):
    identities = {}
    for workload in declaration["workloads"]:
        for backend in declaration["backends"]:
            for suffix in ["dll", "descriptor.bin", "plan"]:
                paths = [ARTIFACTS / name / workload / backend / f"{backend}.{suffix}" for name in declaration["run_names"]]
                hashes = {relative(path): digest(path) for path in paths}
                require(len(set(hashes.values())) == 1, f"Cross-run computation/module bytes differ: {workload}/{backend}/{suffix}")
                identities[f"{workload}/{backend}/{suffix}"] = hashes
        descriptors = [ARTIFACTS / declaration["run_names"][0] / workload / backend / f"{backend}.descriptor.bin" for backend in declaration["backends"]]
        require(len({digest(path) for path in descriptors}) == 1, f"Backend Plans differ: {workload}")
    return identities


def main():
    require(not OUT.exists() and not ARTIFACTS.exists(), "C006 attempt/evidence exists; refusing an undeclared rerun or overwrite")
    OUT.mkdir(parents=True)
    declaration = json.loads(DECLARATION.read_text(encoding="utf-8"))
    base_commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT).decode().strip()
    require(base_commit.startswith(declaration["base_commit"]), "C006 must run from its declared C005 delivery checkpoint")
    historical = preserved_evidence()
    frozen = {relative(path): digest(path) for path in source_paths()}
    review = ROOT / "docs/development/C006/INDEPENDENT_REVIEW.md"
    review_text = review.read_text(encoding="utf-8")
    require("SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION" in review_text, "Independent source/protocol acceptance is required before execution")
    snapshot = OUT / "pre-execution-review.md"
    snapshot.write_bytes(review.read_bytes())
    frozen[relative(snapshot)] = digest(snapshot)
    write_json(OUT / "pre-execution-hashes.json", frozen)
    write_json(OUT / "status.json", {"status": "FROZEN_BEFORE_EXECUTION", "timing_runs_started": 0})
    commands = []
    runs = []
    bindings = {}
    phase = "baseline-integrity"
    try:
        for decision, command in [("C003", ["python", "scripts/validate_development.py", "--historical"]),
                                  ("C004", ["python", "scripts/validate_batch_validation.py", "--historical"]),
                                  ("C005", ["python", "scripts/validate_allocation_validation.py", "--check-git-head"])]:
            commands.append(run(command, f"{decision}-before.log"))
        phase = "analyzer-controls"
        commands.append(run(["python", "scripts/analyze_allocation_benchmark.py", "--self-test"], "analyzer-controls.log"))
        phase = "release-build"
        commands.append(run(["cargo", "build", "--release", "--offline", "--locked", "--example", "allocation_benchmark"], "release-build.log"))
        executable = ROOT / "target/release/examples/allocation_benchmark.exe"
        exe_hash = digest(executable)
        versions = {}
        for tool in ["rustc", "cargo", "clang", "lld-link", "llvm-objdump", "llvm-readobj"]:
            value = subprocess.run([tool, "--version"], cwd=ROOT, capture_output=True, text=True, check=True)
            versions[tool] = (value.stdout + value.stderr).strip()
        hardware_command = ["powershell.exe", "-NoProfile", "-Command",
            "Get-CimInstance Win32_Processor | Select-Object Name, Manufacturer, NumberOfCores, NumberOfLogicalProcessors | ConvertTo-Json -Compress"]
        hardware_result = subprocess.run(hardware_command, cwd=ROOT, capture_output=True, text=True)
        hardware_log = OUT / "hardware.log"
        hardware_log.write_text(hardware_result.stdout + hardware_result.stderr, encoding="utf-8", newline="\n")
        hardware = {"status": "AVAILABLE" if hardware_result.returncode == 0 and hardware_result.stdout.strip() else "UNAVAILABLE",
                    "log": relative(hardware_log), "log_sha256": digest(hardware_log), "query_exit_code": hardware_result.returncode}
        if hardware["status"] == "AVAILABLE":
            hardware["processors"] = json.loads(hardware_result.stdout)
        selected_cpu = None
        raw_paths = []
        for index, (name, layout) in enumerate(zip(declaration["run_names"], declaration["run_layouts"])):
            phase = name
            command = [executable, "--layout", layout, "--out", ARTIFACTS / name]
            if selected_cpu is not None:
                command.extend(["--cpu", str(selected_cpu)])
            write_json(OUT / "status.json", {"status": "TIMING_RUN_STARTED", "phase": phase, "timing_runs_started": index + 1})
            print(f"Starting declared C006 run {name}, layout={layout}, cpu={selected_cpu}", flush=True)
            execution = run(command, f"{name}.log", declaration["maximum_run_wall_seconds"])
            commands.append(execution)
            raw_path = ARTIFACTS / name / "results.json"
            summary = analyze(raw_path)
            bindings[name] = bind_raw_files(raw_path)
            cpu = summary["affinity"]["selected_processor"]
            require(cpu is not None and (selected_cpu is None or selected_cpu == cpu), "Pinned CPU changed")
            selected_cpu = cpu
            analysis_file = OUT / f"{name}-analysis.json"
            write_json(analysis_file, summary)
            runs.append({"name": name, "layout": layout, **execution,
                         "raw_file": relative(raw_path), "raw_sha256": digest(raw_path),
                         "analysis_file": relative(analysis_file), "analysis_sha256": digest(analysis_file)})
            raw_paths.append(raw_path)
            check_hashes(frozen)
            check_hashes(historical)
            require(digest(executable) == exe_hash, "Benchmark executable changed")
            print(f"Retained and independently analyzed {len(summary['cases'])} cases on CPU {selected_cpu}", flush=True)
        phase = "combined-and-preservation"
        combined = analyze_runs(raw_paths)
        combined_file = OUT / "three-run-analysis.json"
        write_json(combined_file, combined)
        stable = stable_artifacts(declaration)
        for decision, command in [("C003", ["python", "scripts/validate_development.py", "--historical"]),
                                  ("C004", ["python", "scripts/validate_batch_validation.py", "--historical"]),
                                  ("C005", ["python", "scripts/validate_allocation_validation.py", "--check-git-head"])]:
            commands.append(run(command, f"{decision}-after.log"))
        check_hashes(frozen)
        check_hashes(historical)
        require(digest(executable) == exe_hash, "Benchmark executable changed")
        record = {"schema": 1, "decision": "C006", "date": "2026-10-02", "status": "EXECUTION_AND_RAW_PROTOCOL_PASS",
                  "base_commit": base_commit,
                  "platform": platform.platform(), "architecture": platform.machine(), "tool_versions": versions, "hardware": hardware,
                  "source_hashes": frozen, "historical_evidence_hashes": historical,
                  "pre_execution_freeze": relative(OUT / "pre-execution-hashes.json"),
                  "pre_execution_independent_review": relative(snapshot), "commands": commands,
                  "benchmark_executable": relative(executable), "benchmark_executable_sha256": exe_hash,
                  "runs": runs, "same_pinned_processor": selected_cpu,
                  "combined_analysis": relative(combined_file), "combined_analysis_sha256": digest(combined_file),
                  "cross_run_module_identity": stable,
                  "raw_identity_file_bindings": bindings,
                  "artifact_hashes": {relative(path): digest(path) for path in sorted(ARTIFACTS.rglob("*")) if path.is_file()},
                  "compiler_runtime_and_pin_unchanged": True, "new_compiler_test_execution": False,
                  "performance_measured": True, "default_promotion": False,
                  "scope": "Exactly three bounded local checked-batch cost runs on unchanged C005 compiler. Raw arithmetic, layout/instance controls and shared-Plan full-horizon differential checks; no universal rank, individual callback tail bound, independent new oracle, DAW/KEEL, cross-platform or hard-realtime proof."}
        write_json(OUT / "validation.json", record)
        write_json(OUT / "status.json", {"status": record["status"], "timing_runs_started": 3})
        print(json.dumps({"status": record["status"], "runs": 3, "same_pinned_processor": selected_cpu, "performance_measured": True, "default_promotion": False}, indent=2), flush=True)
    except Exception as error:
        write_json(OUT / "status.json", {"status": "FAILED_ATTEMPT_RETAINED", "phase": phase, "error": str(error), "completed_timing_runs": len(runs)})
        raise


if __name__ == "__main__":
    main()
