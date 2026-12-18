"""One-time, guarded local compiler relocation; root owns all execution."""

from __future__ import annotations

import base64
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import subprocess
import sys
import time
import tomllib

from campaign_entry import Entry, encoded, recover_into, write_new


ROOT = Path(__file__).resolve().parents[1]
HOME = ROOT / "docs/development/C026/evidence"
ART = ROOT / "artifacts/development-C026"
PIN = "63963bbcaf10b6cf01e1df1909239981d4a192a1"
REFERENCE = "artifacts/development-C022/attempt-03/compiler/audioc.exe"
REFERENCE_SHA = "7a6651e52500be1359294bdc06a712cb55253e1a716a1f22e94281459d1842c4"
FAILED_ATTEMPT_AUDIT = "docs/development/C026/FAILED_ATTEMPT_01.json"
FAILED_ATTEMPT_AUDIT_SHA = "55c1584cb5bb7c583cb6ccbd7b9a84c1f651258e65bf8b101a3043f6a72f5103"
FAILED_ATTEMPT_02_AUDIT = "docs/development/C026/FAILED_ATTEMPT_02.json"
FAILED_ATTEMPT_02_AUDIT_SHA = "b417177306b180670d02e0455bfdf3f962568c14230a4b2b6f4e66a999947631"
LINK_HELP_SHA = "c24aa2b4e62ff6e17631411a2d58e6af13306c4cf6fa0682107205188e7f6afd"
SOURCE_FILES = tuple(sorted("src/" + name for name in (
    "artifact.rs", "compact.rs", "host.rs", "invariants.rs", "lib.rs", "llvm.rs",
    "main.rs", "module.rs", "native.rs", "native_alloc.rs", "native_public.rs",
    "output.rs", "plan.rs", "public.rs", "public_events.rs", "public_image.rs",
    "public_object.rs", "reference.rs", "voice.rs")))
FIXTURES = (
    ("gain", "Gain", "examples/gain.aud"),
    ("memory", "Memory", "examples/recurrence.aud"),
    ("pulse", "IntegerPulse", "examples/integer_pulse.aud"),
    ("math", "MathVoice", "examples/math_voice.aud"),
    ("steps", "RelocatedSteps", "docs/development/C026/literal-steps.aud"),
    ("poly", "Poly", "docs/development/C013/poly.aud"),
)
CELLS = tuple({"id": f"{fixture}-{backend}-O{opt}", "fixture": fixture,
               "processor": processor, "source": source, "backend": backend,
               "opt": opt, "literals": "interned" if fixture == "poly" else "legacy"}
              for fixture, processor, source in FIXTURES
              for backend, opt in ((("llvm", 0), ("llvm", 3)) if fixture == "poly"
                                   else (("native", 3), ("llvm", 0), ("llvm", 3))))
COMPILER_TARGETS = {"musicalqcompiler": ("lib", "lib", "src/lib.rs"),
                    "audioc": ("bin", "bin", "src/main.rs")}
FRONTEND_TARGETS = {"musicalqlang": ("lib", "lib", "src/lib.rs"),
                    "audioc": ("bin", "bin", "src/main.rs"),
                    "bench-compare": ("bin", "bin", "tools/bench_compare.rs"),
                    "icount": ("bin", "bin", "tools/icount.rs"),
                    "audiorun": ("bin", "bin", "src/bin/audiorun.rs"),
                    "build-script-build": ("custom-build", "bin", "build.rs")}
HOST = "x86_64-pc-windows-msvc"
RUST_ROOT = ROOT.parent / "MusicalQ/.tools/rustup/toolchains/1.90.0-x86_64-pc-windows-msvc"
LLVM_BIN = Path("C:/Program Files/LLVM/bin")
MSVC_ROOT = Path("C:/Program Files (x86)/Microsoft Visual Studio/2022/BuildTools/VC/Tools/MSVC/14.44.35207")
SDK_ROOT = Path("C:/Program Files (x86)/Windows Kits/10/Lib/10.0.26100.0")
STEPS = (0xBF000000, 0xBEC00000, 0xBE800000, 0xBE000000,
         0x3E000000, 0x3E800000, 0x3EC00000, 0x3F000000)
NEGATIVES = (("interned", "--llvm-literals", "interned",
              "--llvm-literals interned requires internal llvm build/render or public llvm build with SSA storage; no fallback"),
             ("first-frame", "--llvm-interval-divisions", "first-frame",
              "--llvm-interval-divisions first-frame requires internal llvm block build/render; no fallback"))


class RelocationError(RuntimeError):
    pass


def require(value, message):
    if not value:
        raise RelocationError(message)


def digest(path):
    return sha256(Path(path).read_bytes()).hexdigest()


def plain(path, directory=False):
    try:
        info = Path(path).lstat()
    except OSError as error:
        raise RelocationError(f"ordinary path unavailable: {path}: {error}") from error
    require(not stat.S_ISLNK(info.st_mode) and not (getattr(info, "st_file_attributes", 0) & 0x400),
            f"reparse/alias refused: {path}")
    require((stat.S_ISDIR if directory else stat.S_ISREG)(info.st_mode), f"unexpected type: {path}")
    return info


def member(root, name, must_exist=True):
    root = Path(root).absolute()
    plain(root, True)
    require(root.resolve(strict=True) == root, "noncanonical root")
    relative = Path(name)
    require(not relative.is_absolute() and ".." not in relative.parts and
            all(":" not in part for part in relative.parts), "relative member traversal refused")
    path = root / relative
    require(path != root and path.is_relative_to(root), "member escapes root")
    current = root
    for part in relative.parts[:-1]:
        current /= part
        plain(current, True)
    require(path.resolve(strict=must_exist) == path, "member alias refused")
    if must_exist:
        plain(path)
    return path


def fresh_directory(path):
    path = Path(path).absolute()
    require(path.is_relative_to(ROOT) and path != ROOT, "destination outside workspace")
    plain(path.parent, True)
    require(path.parent.resolve(strict=True) == path.parent and path.resolve(strict=False) == path,
            "destination ancestor alias")
    require(not os.path.lexists(path), "destination occupied; preserve it")
    path.mkdir()
    plain(path, True)
    return path


def population(root):
    result = {}
    plain(root, True)
    def refuse(error):
        raise RelocationError(f"population unreadable: {root}: {error}") from error
    for parent, directories, names in os.walk(root, followlinks=False, onerror=refuse):
        plain(parent, True)
        for directory in directories:
            plain(Path(parent) / directory, True)
        for name in names:
            path = Path(parent) / name
            plain(path)
            result[path.relative_to(ROOT).as_posix()] = digest(path)
    return dict(sorted(result.items()))


def alternate_manifest(original):
    try:
        value = tomllib.loads(original.decode("utf-8"))
    except (UnicodeDecodeError, tomllib.TOMLDecodeError) as error:
        raise RelocationError("original manifest is not valid UTF-8 TOML") from error
    require("workspace" not in value and value.get("dependencies") == {
        "musicalqlang": {"git": "file:///C:/Users/profe/OneDrive/Desktop/Claude%20Projects/MusicalQLang/Repository", "rev": PIN}},
        "original dependency/workspace differs")
    require(not any(key in value for key in ("patch", "replace", "build-dependencies", "dev-dependencies", "target")),
            "unexpected original dependency override")
    line = re.compile(rb'^musicalqlang = \{ git = "[^"\r\n]+", rev = "' + PIN.encode() + rb'" \}(\r?)$', re.MULTILINE)
    replaced, count = line.subn(lambda match: b'musicalqlang = { path = "../frontend" }' + match.group(1), original)
    require(count == 1, "exact original dependency line missing")
    newline = b"\r\n" if b"\r\n" in original else b"\n"
    result = replaced + newline + newline.join((b"[workspace]", b'members = ["."]', b'resolver = "2"', b""))
    expected = {**value, "dependencies": {"musicalqlang": {"path": "../frontend"}},
                "workspace": {"members": ["."], "resolver": "2"}}
    require(tomllib.loads(result.decode("utf-8")) == expected, "alternate manifest changed other settings")
    return result


def admit_metadata(value, compiler, frontend, target):
    compiler, frontend, target = (Path(path).resolve(strict=True) for path in (compiler, frontend, target))
    require(value.get("version") == 1 and value.get("workspace_root") == str(compiler) and
            value.get("target_directory") == str(target), "metadata workspace/target escape")
    packages = value.get("packages", [])
    require(len(packages) == 2 and {p.get("name") for p in packages} == {"musicalqcompiler", "musicalqlang"},
            "metadata package closure differs")
    ids = {}
    for package in packages:
        name = package["name"]
        root = compiler if name == "musicalqcompiler" else frontend
        targets = COMPILER_TARGETS if name == "musicalqcompiler" else FRONTEND_TARGETS
        require(package.get("source") is None and package.get("version") == "0.1.0" and
                package.get("edition") == "2021" and package.get("features") == {} and
                package.get("manifest_path") == str(root / "Cargo.toml"), "metadata package identity escape")
        require(isinstance(package.get("id"), str) and package["id"], "metadata package ID missing")
        ids[name] = package["id"]
        rows = package.get("targets", [])
        require(len(rows) == len(targets) and {row.get("name") for row in rows} == set(targets),
                "metadata target population differs")
        for row in rows:
            kind, crate, path = targets[row["name"]]
            require(row.get("kind") == [kind] and row.get("crate_types") == [crate] and
                    row.get("src_path") == str(root / path), "metadata target source escapes")
        dependencies = package.get("dependencies", [])
        if name == "musicalqlang":
            require(dependencies == [], "frontend has unexpected dependencies")
        else:
            require(len(dependencies) == 1, "compiler dependency closure differs")
            dependency = dependencies[0]
            expected = {"name": "musicalqlang", "source": None, "req": "*", "kind": None,
                        "rename": None, "optional": False, "uses_default_features": True,
                        "features": [], "target": None, "registry": None, "path": str(frontend)}
            require(all(dependency.get(key) == item for key, item in expected.items()),
                    "compiler dependency source/type differs")
    compiler_id, frontend_id = ids["musicalqcompiler"], ids["musicalqlang"]
    require(compiler_id != frontend_id and value.get("workspace_members") == [compiler_id] and
            value.get("workspace_default_members") == [compiler_id], "metadata workspace population differs")
    resolution = value.get("resolve", {})
    require(resolution.get("root") == compiler_id, "metadata graph root differs")
    rows = resolution.get("nodes", [])
    require(len(rows) == 2 and {row.get("id") for row in rows} == set(ids.values()), "metadata graph closure differs")
    for row in rows:
        require(row.get("features") == [], "metadata graph features differ")
        if row["id"] == compiler_id:
            require(row.get("dependencies") == [frontend_id] and row.get("deps") == [{
                "name": "musicalqlang", "pkg": frontend_id, "dep_kinds": [{"kind": None, "target": None}]}],
                "metadata compiler edge differs")
        else:
            require(row.get("dependencies") == [] and row.get("deps") == [], "metadata frontend edge differs")
    return {"compiler_id": compiler_id, "frontend_id": frontend_id,
            "packages": sorted(ids.values()), "target_directory": str(target)}


def check_environment(mapping):
    allowed = {"CARGO_HOME", "RUSTUP_HOME", "RUSTC", "RUSTDOC", "CARGO_TARGET_DIR", "CARGO_BUILD_JOBS",
               "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"}
    relevant = {}
    for name, value in mapping.items():
        upper = name.upper()
        controlled = upper.startswith(("CARGO_", "RUSTC_", "RUSTUP_", "RUSTFLAGS", "RUSTDOCFLAGS")) or upper in ("RUSTC", "RUSTDOC")
        if controlled:
            require(upper in allowed, f"unexpected inherited codegen/config environment: {name}")
            relevant[name] = value
    return dict(sorted(relevant.items()))


def configuration_inventory(cwd, cargo_home):
    cwd, cargo_home = Path(cwd).resolve(strict=True), Path(cargo_home).resolve(strict=True)
    candidates = {directory / ".cargo" / name for directory in (cwd, *cwd.parents)
                  for name in ("config", "config.toml")}
    candidates.update(cargo_home / name for name in ("config", "config.toml"))
    inventory = {}
    for path in sorted(candidates, key=str):
        if os.path.lexists(path):
            plain(path)
            data = path.read_bytes()
            inventory[str(path)] = {"sha256": sha256(data).hexdigest(), "bytes": len(data),
                                    "base64": base64.b64encode(data).decode("ascii")}
        else:
            inventory[str(path)] = None
    if any(item is not None for item in inventory.values()):
        error = RelocationError("undeclared ancestor/Cargo-home configuration")
        error.inventory = inventory
        raise error
    return inventory


def copy_closed(origin, destination, hashmapping):
    try:
        return _copy_closed(origin, destination, hashmapping)
    except OSError as error:
        raise RelocationError(f"source copy failed; partial destination retained: {destination}: {error}") from error


def _copy_closed(origin, destination, hashmapping):
    origin = Path(origin).absolute()
    require(origin == ROOT or origin.is_relative_to(ROOT), "copy origin outside workspace")
    plain(origin, True)
    require(origin.resolve(strict=True) == origin, "copy origin alias")
    retained = {}
    for name, expected in sorted(hashmapping.items()):
        require(re.fullmatch(r"[0-9a-f]{64}", expected) is not None, "invalid admitted source digest")
        path = member(origin, name)
        require(plain(path).st_size <= 4 * 1024 * 1024, "source exceeds declared per-file bound")
        data = path.read_bytes()
        require(sha256(data).hexdigest() == expected, f"admitted source mutated: {name}")
        retained[name] = data
    require(retained, "empty source closure")
    destination = fresh_directory(destination)
    for name, data in retained.items():
        target = destination / name
        target.parent.mkdir(parents=True, exist_ok=True)
        member(destination, name, False)
        write_new(target, data)
    receipt = {"origin": str(origin), "destination": str(destination),
               "files": {name: {"sha256": sha256(data).hexdigest(), "bytes": len(data)}
                         for name, data in retained.items()}}
    check_copy(receipt)
    for name, data in retained.items():
        require(member(destination, name).read_bytes() == data, f"copied source differs: {name}")
        require(member(origin, name).read_bytes() == data, f"source changed during copy: {name}")
    return receipt


def check_copy(receipt, extra_hashes=None):
    """Recheck a complete ordinary-file copy, including declared generated files."""
    origin, destination = (Path(receipt[key]) for key in ("origin", "destination"))
    for root in (origin, destination):
        plain(root, True)
        require(root.resolve(strict=True) == root and (root == ROOT or root.is_relative_to(ROOT)),
                "copied closure root escape/alias")
    expected = dict(receipt["files"])
    for name, info in (extra_hashes or {}).items():
        require(name not in expected, "generated source overlaps copied source")
        expected[name] = info
    observed, directories = {}, set()
    def refuse(error):
        raise RelocationError(f"copied closure unreadable: {destination}: {error}") from error
    for parent, children, names in os.walk(destination, followlinks=False, onerror=refuse):
        plain(parent, True)
        for name in children:
            path = Path(parent) / name
            plain(path, True)
            directories.add(path.relative_to(destination).as_posix())
        for name in names:
            path = Path(parent) / name
            info = plain(path)
            observed[path.relative_to(destination).as_posix()] = {"sha256": digest(path), "bytes": info.st_size}
    allowed_directories = {parent.as_posix() for name in expected for parent in Path(name).parents if parent != Path(".")}
    require(set(observed) == set(expected) and directories == allowed_directories,
            "copied source population differs")
    for name, info in expected.items():
        require(observed[name] == info, f"copied source differs: {name}")
    for name, info in receipt["files"].items():
        path = member(origin, name)
        require(plain(path).st_size == info["bytes"] and digest(path) == info["sha256"],
                f"source changed during copy: {name}")
    return {"destination": str(destination), "files": dict(sorted(observed.items()))}


def check_tools(tools):
    for name, tool in tools.items():
        path = Path(tool["path"])
        plain(path)
        require(path.resolve(strict=True) == path and digest(path) == tool["sha256"], f"tool identity changed: {name}")


class Runner:
    def __init__(self, directory, tools):
        self.directory = Path(directory)
        plain(self.directory, True)
        self.tools = tools
        self.commands = []

    def run(self, name, argv, cwd, env_label, env, timeout=120, expected=(0,)):
        check_tools(self.tools)
        require(re.fullmatch(r"[a-z0-9-]+", name) is not None, "command log name invalid")
        index = len(self.commands)
        base = self.directory / f"{index:03}-{name}"
        begin = time.monotonic()
        failure = None
        try:
            process = subprocess.run([str(value) for value in argv], cwd=cwd, env=env,
                                     capture_output=True, timeout=timeout, check=False)
            stdout, stderr, code = process.stdout, process.stderr, process.returncode
        except subprocess.TimeoutExpired as error:
            stdout, stderr, code = error.stdout or b"", error.stderr or b"", None
            failure = "DECLARED_TIMEOUT"
        except OSError as error:
            stdout, stderr, code = b"", str(error).encode("utf-8"), None
            failure = "PROCESS_START_FAILURE"
        write_new(base.with_suffix(".stdout"), stdout)
        write_new(base.with_suffix(".stderr"), stderr)
        record = {"index": index, "name": name, "argv": [str(value) for value in argv],
                  "cwd": str(Path(cwd)), "environment": env_label, "exit_code": code,
                  "timeout_seconds": timeout, "elapsed_seconds": time.monotonic() - begin,
                  "failure": failure, "stdout": str(base.with_suffix(".stdout")),
                  "stderr": str(base.with_suffix(".stderr")),
                  "stdout_sha256": sha256(stdout).hexdigest(), "stderr_sha256": sha256(stderr).hexdigest()}
        write_new(base.with_suffix(".command.json"), encoded(record))
        self.commands.append(record)
        require(code in expected and failure is None, f"command rejected: {name} exit={code} {failure}: {stderr.decode('utf-8', 'replace')}")
        check_tools(self.tools)
        return stdout, stderr, record


def wav_words(path):
    data = Path(path).read_bytes()
    require(len(data) == 44 + 1920, "WAV extent differs")
    require(data[:4] == b"RIFF" and data[8:16] == b"WAVEfmt " and data[36:40] == b"data", "WAV chunks differ")
    require(struct.unpack_from("<I", data, 4)[0] == len(data) - 8 and
            struct.unpack_from("<IHHIIHH", data, 16) == (16, 3, 1, 48000, 192000, 4, 32) and
            struct.unpack_from("<I", data, 40)[0] == 1920, "WAV format/rate differs")
    words = struct.unpack_from("<480I", data, 44)
    require(all(((word >> 23) & 255) != 255 for word in words), "nonfinite waveform")
    return words


def binary_facts(object_path, dll_path, descriptor):
    """Byte-only x64 headers/export/import admission; no instruction-proof claim."""
    def data(path):
        size = plain(path).st_size
        require(20 <= size <= 16 * 1024 * 1024, "binary header extent outside bound")
        result = Path(path).read_bytes()
        require(len(result) == size, "binary extent changed while reading")
        return result

    obj = data(object_path)
    machine, sections, timestamp, symbols_at, symbols, optional_size, characteristics = struct.unpack_from("<HHIIIHH", obj)
    require(machine == 0x8664 and timestamp == 0 and optional_size == 0 and 1 <= sections <= 96 and
            20 + 40 * sections <= len(obj), "COFF x64/timestamp/header differs")
    for index in range(sections):
        offset = 20 + 40 * index
        raw_size, raw_at, relocations_at, lines_at, relocations, lines = struct.unpack_from("<IIIIHH", obj, offset + 16)
        require((not raw_size or raw_at >= 20 + 40 * sections and raw_at + raw_size <= len(obj)) and
                (not relocations or relocations_at > 0 and relocations_at + relocations * 10 <= len(obj)) and
                (not lines or lines_at > 0 and lines_at + lines * 6 <= len(obj)), "COFF section extent differs")
    require(symbols_at >= 20 + 40 * sections and symbols_at + symbols * 18 + 4 <= len(obj),
            "COFF symbol table extent differs")
    strings_size = struct.unpack_from("<I", obj, symbols_at + symbols * 18)[0]
    require(strings_size >= 4 and symbols_at + symbols * 18 + strings_size <= len(obj), "COFF string extent differs")

    dll = data(dll_path)
    require(len(dll) >= 64 and dll[:2] == b"MZ", "DLL DOS header differs")
    pe = struct.unpack_from("<I", dll, 60)[0]
    require(64 <= pe <= len(dll) - 24 and dll[pe:pe + 4] == b"PE\0\0", "DLL PE signature extent differs")
    dll_machine, dll_sections, dll_timestamp, _, _, dll_optional, dll_characteristics = struct.unpack_from("<HHIIIHH", dll, pe + 4)
    optional = pe + 24
    require(dll_machine == 0x8664 and dll_timestamp == 0 and dll_characteristics & 0x2000 and
            1 <= dll_sections <= 96 and dll_optional >= 112 + 14 * 8 and optional + dll_optional + 40 * dll_sections <= len(dll),
            "DLL x64/timestamp/header differs")
    require(struct.unpack_from("<H", dll, optional)[0] == 0x20B, "DLL PE32+ differs")
    entry_rva = struct.unpack_from("<I", dll, optional + 16)[0]
    dll_flags = struct.unpack_from("<H", dll, optional + 70)[0]
    require(entry_rva == 0 and dll_flags & 0x140 == 0x140, "DLL entry/NX/ASLR policy differs")
    header_size = struct.unpack_from("<I", dll, optional + 60)[0]
    directory_count = struct.unpack_from("<I", dll, optional + 108)[0]
    require(14 <= directory_count <= 16 and 112 + directory_count * 8 <= dll_optional and
            optional + dll_optional + 40 * dll_sections <= header_size <= len(dll), "DLL directory/header extent differs")
    directory = [struct.unpack_from("<II", dll, optional + 112 + 8 * index) for index in range(directory_count)]
    require(directory[1] == (0, 0) and directory[13] == (0, 0), "DLL runtime/delay imports present")
    regions = []
    for index in range(dll_sections):
        offset = optional + dll_optional + index * 40
        virtual_size, virtual_at, raw_size, raw_at = struct.unpack_from("<IIII", dll, offset + 8)
        flags = struct.unpack_from("<I", dll, offset + 36)[0]
        require(not raw_size or raw_at >= header_size and raw_at + raw_size <= len(dll), "DLL section extent differs")
        regions.append((virtual_at, virtual_size, raw_at, raw_size, flags))

    def rva_bytes(rva, size):
        matches = [(raw_at + rva - virtual_at, flags) for virtual_at, _, raw_at, raw_size, flags in regions
                   if rva >= virtual_at and rva - virtual_at + size <= raw_size]
        require(size > 0 and len(matches) == 1, "DLL RVA is outside a unique retained section")
        return dll[matches[0][0]:matches[0][0] + size]

    def name_at(rva):
        raw = bytearray()
        for index in range(128):
            byte = rva_bytes(rva + index, 1)[0]
            if byte == 0:
                try:
                    return raw.decode("ascii")
                except UnicodeDecodeError as error:
                    raise RelocationError("DLL export name is not ASCII") from error
            raw.append(byte)
        raise RelocationError("DLL export name exceeds bound")

    export_rva, export_size = directory[0]
    require(export_rva > 0 and export_size >= 40, "DLL export directory missing")
    exports_data = rva_bytes(export_rva, export_size)
    _, export_timestamp, _, _, _, ordinal_base, function_count, name_count, functions_at, names_at, ordinals_at = struct.unpack_from("<IIHH7I", exports_data)
    require(export_timestamp == 0 and function_count == name_count == 3, "DLL export population/timestamp differs")
    functions = struct.unpack("<3I", rva_bytes(functions_at, 12))
    names = struct.unpack("<3I", rva_bytes(names_at, 12))
    ordinals = struct.unpack("<3H", rva_bytes(ordinals_at, 6))
    require(set(ordinals) == {0, 1, 2}, "DLL export ordinal ownership differs")
    exports = {}
    for name_rva, ordinal in zip(names, ordinals, strict=True):
        name = name_at(name_rva)
        function_rva = functions[ordinal]
        require(name not in exports and function_rva > 0 and not export_rva <= function_rva < export_rva + export_size,
                "DLL duplicate/forwarded export")
        executable_sections = [region for region in regions if region[0] <= function_rva < region[0] + region[3] and region[4] & 0x20000000]
        require(len(executable_sections) == 1, "DLL export not owned by executable section")
        exports[name] = {"ordinal": ordinal_base + ordinal, "rva": function_rva}
    require(set(exports) == {"mq_query_v1", "mq_process_v1", "mq_tick_v1"}, "DLL owned export names differ")
    require(dll.count(descriptor) == 1, "DLL exact descriptor embedding differs")
    return {"coff": {"machine": machine, "timestamp": timestamp, "sections": sections, "symbols": symbols,
                      "optional_header_bytes": optional_size, "characteristics": characteristics},
            "pe": {"machine": dll_machine, "timestamp": dll_timestamp, "optional_magic": 0x20B,
                   "sections": dll_sections, "characteristics": dll_characteristics, "entry_rva": entry_rva,
                   "dll_characteristics": dll_flags, "export_timestamp": export_timestamp,
                   "exports": dict(sorted(exports.items())), "import_directory": list(directory[1]),
                   "delay_import_directory": list(directory[13]), "descriptor_occurrences": 1}}


def artifact_facts(output, cell, inspection):
    stem = output / cell["backend"]
    data = stem.with_suffix(".descriptor.bin").read_bytes()
    require(len(data) >= 92, "descriptor truncated")
    header = struct.unpack_from("<16I", data)
    identity = struct.unpack_from("<7I", data, 64)
    require(header[0:4] == (0x3143514D, len(data), 1, 0) and
            header[7:10] == (4096, 1024, 0x9FC0) and header[11:13] == (1, 1) and
            header[13:] == (len(data) - 64, 0, 0), "descriptor ABI facts differ")
    require(identity[0] in (1, 2, 3) and identity[1] == header[10] and identity[3:5] == header[5:7] and
            header[4] == identity[2] + identity[3] + 2, "descriptor shape differs")
    metadata = json.loads(stem.with_suffix(".metadata.json").read_bytes())
    fixed = {"schema": 2, "kernel_abi": "mq_process_v1", "module_abi": "mq_query_v1-exact-plan-v1",
             "tick_baseline": "mq_tick_v1", "max_frames": 4096, "max_events": 1024,
             "compiler": "musicalqcompiler-0.1.0", "language_revision": PIN, "backend": cell["backend"],
             "fallback": False, "target": HOST, "features": "SSE2", "numerical_policy": "strict-f32-ftz-daz-0x9fc0",
             "llvm_opt": cell["opt"], "context_bytes": header[4] * 4, "state_words": header[5],
             "parameter_words": header[6], "plan_values": identity[2]}
    require(all(metadata.get(key) == expected for key, expected in fixed.items()), "metadata fixed facts differ")
    require(metadata.get("llvm_literals", "legacy") == cell["literals"] and
            metadata.get("llvm_interval_divisions", "legacy") == "legacy", "policy/default facts differ")
    if cell["fixture"] == "poly":
        require(identity[2:5] == (2049, 64, 37), "original Poly shape differs")
    require(stem.with_suffix(".plan").read_bytes() == inspection, "inspection/retained Plan differ")
    receipt = json.loads(stem.with_suffix(".build-state.json").read_bytes())
    require(receipt.get("status") == "accepted", "compiler builder did not accept")
    words = wav_words(stem.with_suffix(".wav"))
    if cell["fixture"] in ("gain", "memory", "poly"):
        require(all((word & 0x7FFFFFFF) == 0 for word in words), "expected inactive/zero-input fixture nonzero")
    if cell["fixture"] == "math":
        require(any((word & 0x7FFFFFFF) != 0 for word in words), "embedded math fixture silent")
    if cell["fixture"] == "pulse":
        require(words == tuple(0x3E800000 if (frame // 32) % 2 == 0 else 0xBE800000 for frame in range(480)),
                "independent pulse words differ")
    if cell["fixture"] == "steps":
        require(words == STEPS * 60, "independent stepped words differ")
    suffixes = ("plan", "descriptor.bin", "source.aud", "obj", "dll", "wav") + (
        ("bin", "s") if cell["backend"] == "native" else ("ll",))
    files = {suffix: {"path": str(stem.with_suffix("." + suffix)), "sha256": digest(stem.with_suffix("." + suffix))}
             for suffix in suffixes}
    return {"descriptor_header": list(header), "identity_header": list(identity), "metadata": metadata,
            "binary_facts": binary_facts(stem.with_suffix(".obj"), stem.with_suffix(".dll"), data),
            "frames": 480, "words_sha256": sha256(struct.pack("<480I", *words)).hexdigest(), "files": files}


def historical_admission(bindings):
    """Admit the full declared old-artifact map before any reference request."""
    require(isinstance(bindings, list) and bindings, "historical bindings not declared")
    known = json.loads(member(ROOT, "docs/development/C022/evidence/validation.json").read_bytes())["artifact_hashes"]
    expected = {(cell["id"], suffix) for cell in CELLS if cell["fixture"] != "steps"
                for suffix in (("plan", "descriptor.bin", "obj", "dll") +
                               (("bin", "s") if cell["backend"] == "native" else ("ll",)))}
    observed, hashes = set(), {}
    for binding in bindings:
        require(isinstance(binding, dict) and set(binding) == {"cell", "suffix", "path", "sha256"},
                "historical binding shape differs")
        identity = (binding["cell"], binding["suffix"])
        require(identity in expected and identity not in observed and binding["path"] not in hashes,
                "historical binding population differs")
        require(known.get(binding["path"]) == binding["sha256"], "historical binding is not an accepted C022 artifact")
        require(digest(member(ROOT, binding["path"])) == binding["sha256"], "historical declared input changed")
        observed.add(identity)
        hashes[binding["path"]] = binding["sha256"]
    require(observed == expected, "historical binding closure differs")
    return dict(sorted(hashes.items()))


def current_artifact(info):
    path = Path(info["path"])
    require(path.is_relative_to(ROOT), "retained artifact outside workspace")
    plain(path)
    require(path.resolve(strict=True) == path, "retained artifact alias")
    data = path.read_bytes()
    require(sha256(data).hexdigest() == info["sha256"], "retained artifact changed after cell admission")
    return data


def check_cli_inputs(root, inputs):
    expected = {fixture + ".aud": {"sha256": info["sha256"], "bytes": info["bytes"]}
                for fixture, info in inputs.items()}
    check_copy({"origin": str(root / "inputs"), "destination": str(root / "inputs"), "files": expected})
    for info in inputs.values():
        source = member(ROOT, info["source"])
        require(plain(source).st_size == info["bytes"] and digest(source) == info["sha256"], "frozen fixture source changed")


def cli_set(label, root, executable, runner, environment, prior_sets=(), historical_bindings=(), fixture_hashes=None):
    plain(executable)
    executable_sha = digest(executable)
    inputs = fresh_directory(root / "inputs")
    input_records = {}
    for fixture, processor, source in FIXTURES:
        data = member(ROOT, source).read_bytes()
        if fixture_hashes is not None:
            require(sha256(data).hexdigest() == fixture_hashes[source], "predeclared fixture changed before copy")
        write_new(inputs / (fixture + ".aud"), data)
        input_records[fixture] = {"path": str(inputs / (fixture + ".aud")), "source": source,
                                  "sha256": sha256(data).hexdigest(), "bytes": len(data)}
    read_only, inspections, positives, negatives = [], {}, [], []
    comparisons, historical_comparisons, waveform_comparisons = [], [], []
    output_root = fresh_directory(root / "outputs")
    for fixture, processor, source in FIXTURES:
        input_path = inputs / (fixture + ".aud")
        for operation in ("check", "inspect"):
            check_cli_inputs(root, input_records)
            stdout, stderr, command = runner.run(f"{label}-{fixture}-{operation}",
                [executable, operation, input_path, "--processor", processor], root, label, environment)
            require(not stderr and digest(executable) == executable_sha, "read-only CLI diagnostic/identity differs")
            if operation == "inspect":
                inspections[fixture] = stdout
            else:
                require(stdout.startswith(f"verified {processor}: ".encode()), "check did not verify fixture")
            read_only.append({"fixture": fixture, "operation": operation, "command_index": command["index"]})
    for cell in CELLS:
        check_cli_inputs(root, input_records)
        output = output_root / cell["id"]
        require(not os.path.lexists(output), "CLI output reuse refused")
        argv = [executable, "render", inputs / (cell["fixture"] + ".aud"), "--out", output,
                "--processor", cell["processor"], "--abi", "internal", "--backend", cell["backend"],
                "--llvm-opt", str(cell["opt"]), "--kernel", "block", "--seconds", "0.01",
                "--llvm-literals", cell["literals"], "--llvm-interval-divisions", "legacy"]
        stdout, stderr, command = runner.run(f"{label}-{cell['id'].lower()}", argv, root, label, environment)
        require(not stderr and b"executed Windows x64 native kernel: 480 frames ->" in stdout and
                digest(executable) == executable_sha, "CLI render/identity did not complete")
        require((output / (cell["backend"] + ".source.aud")).read_bytes() == member(ROOT, cell["source"]).read_bytes(),
                "retained source differs")
        record = {**cell, "output": str(output), "command_index": command["index"],
                  **artifact_facts(output, cell, inspections[cell["fixture"]])}
        write_new(root / (cell["id"] + ".cell.json"), encoded(record))
        admitted_comparisons, admitted_historical, admitted_waveforms = [], [], []
        for binding in historical_bindings:
            if binding["cell"] == cell["id"]:
                old = member(ROOT, binding["path"])
                current = record["files"][binding["suffix"]]
                require(digest(old) == binding["sha256"] and current_artifact(current) == old.read_bytes(),
                        f"historical artifact equality rejected: {cell['id']} {binding['suffix']}")
                admitted_historical.append({**binding, "reference_path": current["path"], "command_index": command["index"]})
        for prior in prior_sets:
            other = next((item for item in prior["positives"] if item["id"] == cell["id"]), None)
            require(other is not None and set(other["files"]) == set(record["files"]), "cell comparison population differs")
            for suffix, first in other["files"].items():
                second = record["files"][suffix]
                require(current_artifact(first) == current_artifact(second),
                        f"declared raw artifact equality rejected: {cell['id']} {suffix}")
                admitted_comparisons.append({"cell": cell["id"], "suffix": suffix, "left": prior["label"], "right": label,
                                            "sha256": first["sha256"], "command_index": command["index"]})
        for other in positives:
            if other["fixture"] == cell["fixture"]:
                require(current_artifact(other["files"]["wav"]) == current_artifact(record["files"]["wav"]),
                        "backend waveform equality rejected")
                admitted_waveforms.append({"set": label, "fixture": cell["fixture"], "left": other["id"], "right": cell["id"],
                                           "sha256": record["files"]["wav"]["sha256"], "command_index": command["index"]})
        write_new(root / (cell["id"] + ".admission.json"), encoded({"cell": cell["id"], "command_index": command["index"],
            "comparisons": admitted_comparisons, "historical_comparisons": admitted_historical,
            "waveform_comparisons": admitted_waveforms}))
        comparisons.extend(admitted_comparisons)
        historical_comparisons.extend(admitted_historical)
        waveform_comparisons.extend(admitted_waveforms)
        positives.append(record)
    for name, flag, value, diagnostic in NEGATIVES:
        check_cli_inputs(root, input_records)
        absent_input = root / ("absent-" + name + ".aud")
        absent_output = root / ("absent-output-" + name)
        require(not os.path.lexists(absent_input) and not os.path.lexists(absent_output), "negative namespace occupied")
        stdout, stderr, command = runner.run(f"{label}-refuse-{name}",
            [executable, "render", absent_input, "--backend", "native", flag, value, "--out", absent_output],
            root, label, environment, expected=(1,))
        require(stdout == b"" and stderr == ("error: " + diagnostic + "\n").encode() and
                not os.path.lexists(absent_input) and not os.path.lexists(absent_output) and
                digest(executable) == executable_sha, "policy refusal differs/created output")
        negatives.append({"name": name, "command_index": command["index"], "input": str(absent_input), "output": str(absent_output)})
    check_cli_inputs(root, input_records)
    return {"label": label, "root": str(root), "executable": str(executable), "executable_sha256": executable_sha,
            "inputs": input_records, "read_only": read_only, "positives": positives, "negatives": negatives,
            "comparisons": comparisons, "historical_comparisons": historical_comparisons,
            "waveform_comparisons": waveform_comparisons}


def path_hashes(mapping):
    for name, expected in mapping.items():
        require(digest(member(ROOT, name)) == expected, f"frozen input/evidence changed: {name}")


def admit_declaration(declaration, frontend_hashes):
    require(declaration.get("source_pin") == PIN and declaration.get("original_reference") == {
        "path": REFERENCE, "sha256": REFERENCE_SHA}, "declared source/reference differs")
    require(declaration.get("cells") == list(CELLS) and declaration.get("compiler_sources") == list(SOURCE_FILES) and
            declaration.get("frontend_sources") == sorted(frontend_hashes), "declared source/cell population differs")
    fixtures = declaration.get("fixture_hashes")
    require(isinstance(fixtures, dict) and set(fixtures) == {source for _, _, source in FIXTURES}, "declared fixture population differs")
    path_hashes(fixtures)
    require(declaration.get("tool_constraints") == {"rust": "1.90.0", "cargo": "1.90.0", "audio_llvm": "22.1.8",
            "host": HOST, "MSVC": MSVC_ROOT.name, "SDK": SDK_ROOT.name}, "declared tool constraints differ")
    require(declaration.get("negative_policy_names") == [name for name, _, _, _ in NEGATIVES] and
            declaration.get("controls_script") == "tests/compiler_relocation.py" and declaration.get("control_count") == 24,
            "declared controls differ")
    require(all(declaration.get(key) == value for key, value in {
        "planned_positive_cells": 51, "planned_frames": 24480, "planned_read_only_requests": 36,
        "planned_negative_requests": 6, "planned_relocated_builds": 2}.items()), "declared campaign counts differ")


def external_inventory(directories):
    result = {}
    for directory in directories:
        plain(directory, True)
        selected = [path for path in directory.iterdir() if path.suffix.lower() in (".lib", ".rlib", ".dll")]
        require(selected, "installed host library directory lacks declared inputs")
        for path in selected:
            plain(path)
            require(path.resolve(strict=True) == path, "installed host library alias")
            result[str(path)] = digest(path)
    return dict(sorted(result.items()))


def failed_attempt_spec(previous):
    """Only the two reviewed closed entries have declared successors."""
    previous = Path(previous).absolute()
    choices = ((HOME, 1, FAILED_ATTEMPT_AUDIT, FAILED_ATTEMPT_AUDIT_SHA,
                "3e355d46ce01347fc9271f15d34294fd12522df08bbb5c82ea7b514655367548", 11, 52, 1),
               (HOME.parent / "evidence-recovery01", 2, FAILED_ATTEMPT_02_AUDIT, FAILED_ATTEMPT_02_AUDIT_SHA,
                "76e27f351ef8eb86d53583f4de835463013417d6e8d508456311ce6d9ea25157", 12, 69, 6))
    for home, number, audit, audit_sha, reservation, home_count, attempt_count, command_count in choices:
        if previous == home:
            return {"number": number, "audit": {"path": audit, "sha256": audit_sha}, "reservation": reservation,
                    "home_count": home_count, "attempt_count": attempt_count, "command_count": command_count,
                    "attempt": f"artifacts/development-C026/attempt-{number:02}",
                    "successor": HOME.parent / f"evidence-recovery{number:02}",
                    "marker": f"C026_RECOVERY_{number:02}_SOURCE_PROTOCOL_ACCEPTED".encode("ascii")}
    raise RelocationError("only the two declared failed C026 homes may recover")


def admit_link_help(stdout, stderr, command, reference_root):
    require(command.get("index") == 5 and command.get("name") == "version-link" and
            command.get("argv") == [str(MSVC_ROOT / "bin/Hostx64/x64/link.exe"), "/?"] and
            command.get("cwd") == str(reference_root) and command.get("environment") == "reference" and
            command.get("timeout_seconds") == 30 and command.get("exit_code") == 1100 and command.get("failure") is None and
            not stderr and sha256(stdout).hexdigest() == LINK_HELP_SHA and
            command.get("stdout_sha256") == LINK_HELP_SHA and command.get("stderr_sha256") == sha256(b"").hexdigest() and
            stdout.startswith(b"Microsoft (R) Incremental Linker Version 14.44.35228.0\r\n"),
            "pinned MSVC help status/complete streams/version differs")


def failed_attempt_admission(previous, expected_reservation):
    """Read the finite failed closure; repaired ROOT files are separate."""
    previous = Path(previous).absolute()
    spec = failed_attempt_spec(previous)
    require(expected_reservation == spec["reservation"], "declared failed reservation differs")
    audit_path = member(ROOT, spec["audit"]["path"])
    require(digest(audit_path) == spec["audit"]["sha256"], "preserved failure audit changed")
    audit = json.loads(audit_path.read_bytes())
    require(audit.get("schema") == 1 and audit.get("decision") == "C026" and
            audit.get("status") == f"FAILED_ATTEMPT_{spec['number']:02}_PRESERVED" and
            audit.get("failed_home") == previous.relative_to(ROOT).as_posix() and
            audit.get("failed_attempt") == spec["attempt"] and
            audit.get("reservation_sha256") == expected_reservation,
            "failed entry/recovery declaration differs")
    old_attempt = ROOT / audit["failed_attempt"]
    require(len(audit["home_hashes"]) == spec["home_count"] and len(audit["attempt_hashes"]) == spec["attempt_count"] and
            population(previous) == audit["home_hashes"] and population(old_attempt) == audit["attempt_hashes"],
            "preserved failed namespace population/bytes changed")
    require(not os.path.lexists(previous / "validation.json") and digest(previous / ".campaign-entry.json") == expected_reservation,
            "failed entry is not closed without a receipt")
    outcome = json.loads(member(previous, ".campaign-outcome.json").read_bytes())
    require(outcome.get("status") == "FAILED" and outcome.get("receipt_present") is False and
            outcome.get("reservation_sha256") == expected_reservation, "failed outcome differs")
    failure = json.loads(member(old_attempt, "failure.json").read_bytes())
    require(failure.get("status") == "C026_FAILED_RETAINED" and failure.get("commands_completed") == spec["command_count"],
            "preserved failure phase differs")
    if spec["number"] == 1:
        command = json.loads(member(old_attempt, "commands/000-predecessor-validation.command.json").read_bytes())
        require(command.get("index") == 0 and command.get("name") == "predecessor-validation" and command.get("exit_code") == 1 and
                command.get("failure") is None and not member(old_attempt, "commands/000-predecessor-validation.stdout").read_bytes() and
                b"FileNotFoundError: [WinError 2]" in member(old_attempt, "commands/000-predecessor-validation.stderr").read_bytes(),
                "original predecessor PATH failure differs")
    else:
        command_names = ("predecessor-validation", "relocation-controls", "version-git", "version-rustc", "version-cargo", "version-link")
        require(audit.get("main_commands") == 6 and audit.get("main_command_names") == list(command_names) and
                audit.get("previous_audit") == {"path": FAILED_ATTEMPT_AUDIT, "sha256": FAILED_ATTEMPT_AUDIT_SHA} and
                audit.get("compiler_builds") == audit.get("audio_modules") == audit.get("rendered_frames") == 0,
                "preserved linker-help failure population differs")
        for index, name in enumerate(command_names):
            stem = f"commands/{index:03}-{name}"
            command = json.loads(member(old_attempt, stem + ".command.json").read_bytes())
            stdout, stderr = (member(old_attempt, stem + suffix).read_bytes() for suffix in (".stdout", ".stderr"))
            require(command.get("index") == index and command.get("name") == name and command.get("failure") is None and
                    command.get("stdout_sha256") == sha256(stdout).hexdigest() and
                    command.get("stderr_sha256") == sha256(stderr).hexdigest(), "preserved command/stream binding differs")
            if index == 5:
                admit_link_help(stdout, stderr, command, old_attempt / "reference")
            else:
                require(command.get("exit_code") == 0, "preserved pre-link command failed")
        controls = json.loads(member(old_attempt, "controls.json").read_bytes())
        require(controls == audit["controls"] and controls.get("status") == "C026_RELOCATION_CONTROLS_PASS" and
                controls.get("tests_run") == len(controls.get("control_names", ())) == 24 and
                controls.get("failures") == controls.get("errors") == controls.get("skips") == 0,
                "preserved controls differ")
    old_map = json.loads(member(old_attempt, "failed-artifact-hashes.json").read_bytes())
    require(old_map == {name: value for name, value in audit["attempt_hashes"].items()
                       if name != audit["failed_attempt"] + "/failed-artifact-hashes.json"},
            "original failed artifact manifest differs")
    old_frozen = json.loads(member(old_attempt, "pre-execution.json").read_bytes())
    archive = old_attempt / "sources/frozen"
    files = {name: {"sha256": expected, "bytes": plain(member(archive, name)).st_size}
             for name, expected in old_frozen["source_hashes"].items()}
    check_copy({"origin": str(archive), "destination": str(archive), "files": files})
    if spec["number"] == 2:
        require(old_frozen["recovery"]["failed_attempt_audit"] == audit["previous_audit"], "earlier failed audit link differs")
        check_recovery(old_frozen["recovery"])
    return spec["audit"]


def check_recovery(recovery):
    receipt = recovery["receipt"]
    spec = failed_attempt_spec(receipt["previous"])
    keys = {"receipt", "receipt_path", "receipt_sha256", "failed_attempt_audit"}
    require(set(recovery) == (keys | {"previous_recovery"} if spec["number"] == 2 else keys) and
            set(receipt) == {"schema", "previous", "previous_entry_preserved", "reservation_sha256", "outcome_sha256"} and
            receipt.get("schema") == 1 and receipt.get("previous_entry_preserved") is True and
            receipt.get("outcome_sha256") == digest(member(Path(receipt["previous"]), ".campaign-outcome.json")) and
            recovery["receipt_path"] == (spec["successor"] / "recovery.json").relative_to(ROOT).as_posix(),
            "explicit recovery link shape/namespace/outcome differs")
    require(failed_attempt_admission(Path(receipt["previous"]), receipt["reservation_sha256"]) == recovery["failed_attempt_audit"],
            "recovery original failure binding differs")
    path = member(ROOT, recovery["receipt_path"])
    require(digest(path) == recovery["receipt_sha256"] and json.loads(path.read_bytes()) == receipt,
            "explicit recovery link changed")
    if spec["number"] == 2:
        prior = json.loads(member(ROOT / spec["attempt"], "pre-execution.json").read_bytes())["recovery"]
        require(recovery["previous_recovery"] == prior, "prior recovery closure differs")
        check_recovery(prior)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--recover-from", type=Path)
    parser.add_argument("--home", type=Path)
    parser.add_argument("--expected-reservation-sha")
    options = parser.parse_args(argv)
    selected = (options.recover_from, options.home, options.expected_reservation_sha)
    if any(value is not None for value in selected) and not all(value is not None for value in selected):
        parser.error("explicit recovery requires --recover-from, --home and --expected-reservation-sha together")
    recovery = None
    if options.recover_from is None:
        entry = Entry.claim(ROOT, HOME)
    else:
        spec = failed_attempt_spec(options.recover_from)
        require(Path(options.home).absolute() == spec["successor"], "only the reviewed finite recovery successor is admitted")
        failed_audit = failed_attempt_admission(options.recover_from, options.expected_reservation_sha)
        previous_recovery = (json.loads(member(ROOT / spec["attempt"], "pre-execution.json").read_bytes())["recovery"]
                             if spec["number"] == 2 else None)
        entry = recover_into(ROOT, options.recover_from, options.home, options.expected_reservation_sha)
        recovery_path = member(entry.home, "recovery.json")
        recovery = {"receipt": json.loads(recovery_path.read_bytes()), "receipt_path": recovery_path.relative_to(ROOT).as_posix(),
                    "receipt_sha256": digest(recovery_path), "failed_attempt_audit": failed_audit}
        if previous_recovery is not None:
            recovery["previous_recovery"] = previous_recovery
    retained_state = {}

    def qualify(entry):
        review = member(ROOT, "docs/development/C026/INDEPENDENT_REVIEW.md")
        require(b"C026_SOURCE_PROTOCOL_ACCEPTED" in review.read_bytes(), "C026 source acceptance missing")
        if recovery is not None:
            require(failed_attempt_spec(recovery["receipt"]["previous"])["marker"] in review.read_bytes(),
                    "C026 recovery source acceptance missing")
            check_recovery(recovery)
        declaration = json.loads(member(ROOT, "docs/development/C026/declaration.json").read_bytes())
        require(declaration.get("schema") == 1 and declaration.get("decision") == "C026", "declaration differs")
        base = declaration["base_commit"]
        require(re.fullmatch(r"[0-9a-f]{40}", base) is not None, "exact checkpoint required")
        git_found = shutil.which("git")
        require(git_found is not None, "Git executable missing")
        git = Path(git_found).resolve(strict=True)
        predecessor_home = ROOT / "docs/development/C025/evidence"
        predecessor = json.loads((predecessor_home / "validation.json").read_bytes())
        independent = json.loads((predecessor_home / "independent-review.json").read_bytes())
        delivery = json.loads((predecessor_home / "delivery.json").read_bytes())
        require(predecessor["status"] == "C025_SOURCE_PROVISION_QUALIFICATION_PASS" and
                independent["status"] == "C025_INDEPENDENT_RETAINED_REVIEW_PASS" and
                independent["validation_sha256"] == digest(predecessor_home / "validation.json"), "C025 predecessor unaccepted")
        checkpoint_tools = {name: {key: predecessor["tools"][name][key] for key in ("path", "sha256")}
                            for name in ("git", "python")}
        require(str(git) == checkpoint_tools["git"]["path"] and
                str(Path(sys.executable).resolve(strict=True)) == checkpoint_tools["python"]["path"],
                "C025 admission tool path changed")
        check_tools(checkpoint_tools)
        check_environment(os.environ)
        checkpoint_environment = {name: value for name, value in os.environ.items()
                                  if name.upper() in {"SYSTEMROOT", "WINDIR", "TEMP", "TMP", "COMSPEC", "PATHEXT",
                                                     "USERPROFILE", "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA"}}
        checkpoint_environment["PATH"] = os.pathsep.join((str(git.parent), str(Path(os.environ["SystemRoot"]) / "System32")))
        checkpoint_runner = Runner(fresh_directory(entry.home / "checkpoint-commands"), checkpoint_tools)
        stdout, _, _ = checkpoint_runner.run("checkpoint-head", [git, "rev-parse", "HEAD"], ROOT,
                                             "checkpoint", checkpoint_environment, timeout=30)
        require(stdout.decode("ascii").strip() == base, "base checkpoint differs")
        stdout, _, _ = checkpoint_runner.run("checkpoint-delivery", [git, "show", "HEAD:docs/development/C025/evidence/delivery.json"],
                                             ROOT, "checkpoint", checkpoint_environment, timeout=30)
        require(stdout == (predecessor_home / "delivery.json").read_bytes(), "C025 delivery not checkpointed")
        checkpoint_runner.run("checkpoint-ancestor", [git, "merge-base", "--is-ancestor", delivery["code_evidence_checkpoint"], base],
                              ROOT, "checkpoint", checkpoint_environment, timeout=30)
        checkpoint_hashes = population(checkpoint_runner.directory)
        inherited = {**predecessor["source_hashes"], **predecessor["inherited_source_hashes"]}
        historical = {name: value for decision in ("C023", "C024", "C025")
                      for name, value in population(ROOT / f"docs/development/{decision}").items()
                      if "__pycache__" not in Path(name).parts and not name.endswith(".pyc")}
        path_hashes(inherited)
        for mapping in (predecessor["artifact_hashes"], predecessor["historical_evidence_hashes"], independent["evidence_hashes"]):
            path_hashes(mapping)
        source_receipt = predecessor["source_receipt"]
        admitted = Path(source_receipt["destination"])
        receipt_path = admitted / "source-receipt.json"
        require(json.loads(receipt_path.read_bytes()) == source_receipt and source_receipt["pin"] == PIN,
                "C025 source terminal receipt differs")
        from provision_frontend import Blob, Snapshot, Tree, _validate
        front_snapshot = Snapshot(str(admitted), PIN, source_receipt["tree"],
            base64.b64decode(source_receipt["git_proof"]["commit_base64"], validate=True),
            tuple(Tree(oid, base64.b64decode(data, validate=True)) for oid, data in sorted(source_receipt["git_proof"]["trees"].items())),
            tuple(Blob(name, info["mode"], info["git_blob"], member(admitted, name).read_bytes(), info["sha256"])
                  for name, info in sorted(source_receipt["files"].items())))
        _validate(front_snapshot)
        frontend_hashes = {blob.path: blob.sha256 for blob in front_snapshot.files}
        admit_declaration(declaration, frontend_hashes)
        historical_inputs = historical_admission(declaration["historical_bindings"])
        historical["docs/development/C022/evidence/validation.json"] = digest(member(ROOT, "docs/development/C022/evidence/validation.json"))
        require(digest(ROOT / REFERENCE) == REFERENCE_SHA, "original CLI identity differs")
        require(tuple(population(ROOT / "src")) == SOURCE_FILES,
                "compiler source closure differs")
        ART.mkdir(exist_ok=True)
        numbers = [int(p.name[8:]) for p in ART.glob("attempt-*") if p.is_dir() and p.name[8:].isdigit()]
        attempt = fresh_directory(ART / f"attempt-{max(numbers, default=0) + 1:02}")
        retained_state["attempt"] = attempt
        snapshot_review = attempt / "pre-execution-review.md"
        write_new(snapshot_review, review.read_bytes())
        names = [*SOURCE_FILES, "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "scripts/campaign_entry.py",
                 "scripts/provision_frontend.py", "scripts/record_c026.py", "scripts/validate_c026.py",
                 "docs/development/C026/EXPERIMENT.md", "docs/development/C026/declaration.json",
                 declaration["controls_script"], *declaration["additional_sources"],
                 *(source for fixture, processor, source in FIXTURES), snapshot_review.relative_to(ROOT).as_posix()]
        if recovery is not None:
            names.append(FAILED_ATTEMPT_AUDIT)
            if "previous_recovery" in recovery:
                names.append(FAILED_ATTEMPT_02_AUDIT)
        sources = {name: digest(member(ROOT, name)) for name in sorted(set(names))}
        archive = fresh_directory(attempt / "sources")
        copy_receipt = copy_closed(ROOT, archive / "frozen", sources)
        write_new(attempt / "incoming-handoff.md", (ROOT / "CODEX HANDOFF.md").read_bytes())
        incoming_handoff = digest(ROOT / "CODEX HANDOFF.md")
        predecessor_record = {"validation_sha256": digest(predecessor_home / "validation.json"),
            "independent_sha256": digest(predecessor_home / "independent-review.json"),
            "delivery_sha256": digest(predecessor_home / "delivery.json"),
            "source_receipt_path": receipt_path.relative_to(ROOT).as_posix(), "source_receipt_sha256": digest(receipt_path),
            "checkpoint": delivery["code_evidence_checkpoint"]}
        frozen = {"source_hashes": sources, "inherited_source_hashes": inherited,
                  "historical_evidence_hashes": historical, "historical_input_hashes": historical_inputs,
                  "checkpoint_commands": checkpoint_runner.commands, "checkpoint_environment": checkpoint_environment,
                  "checkpoint_command_hashes": checkpoint_hashes,
                  "base_commit": base, "predecessor": predecessor_record, "recovery": recovery}
        write_new(attempt / "pre-execution.json", encoded(frozen))
        logs = fresh_directory(attempt / "commands")
        reference_root = fresh_directory(attempt / "reference")
        reference_copy = copy_closed((ROOT / REFERENCE).parent, reference_root / "compiler", {"audioc.exe": REFERENCE_SHA})
        reference_cli = Path(reference_copy["destination"]) / "audioc.exe"
        old_tools = json.loads((ROOT / "docs/development/C023/evidence/validation.json").read_bytes())["tool_hashes"]
        rustc, cargo = (RUST_ROOT / "bin" / (name + ".exe") for name in ("rustc", "cargo"))
        linker = MSVC_ROOT / "bin/Hostx64/x64/link.exe"
        tool_paths = {"python": Path(sys.executable).resolve(strict=True), "git": git, "rustc": rustc, "cargo": cargo,
                      "link": linker, "reference-cli": reference_cli,
                      **{name: LLVM_BIN / (name + ".exe") for name in ("clang", "lld-link", "llvm-objdump", "llvm-readobj")}}
        tools = {name: {"path": str(path.resolve(strict=True)), "sha256": digest(path)} for name, path in tool_paths.items()}
        for name in ("rustc", "cargo", "clang", "lld-link", "llvm-objdump", "llvm-readobj"):
            require(tools[name]["sha256"] == old_tools[str(Path(tools[name]["path"]))], "retained Rust/LLVM tool changed")
        require(tools["python"]["sha256"] == predecessor["tools"]["python"]["sha256"] and
                tools["git"]["sha256"] == predecessor["tools"]["git"]["sha256"], "C025 Python/Git changed")
        external_directories = [RUST_ROOT / "lib/rustlib" / HOST / "lib", RUST_ROOT / "bin",
                                MSVC_ROOT / "lib/x64", MSVC_ROOT / "bin/Hostx64/x64",
                                SDK_ROOT / "ucrt/x64", SDK_ROOT / "um/x64"]
        external = external_inventory(external_directories)
        inherited_environment = check_environment(os.environ)
        write_new(attempt / "tool-admission.json", encoded({"tools": tools, "external_libraries": external,
                                                          "inherited_environment": inherited_environment}))
        runner = Runner(logs, tools)
        retained_state["runner"] = runner
        cli_sets, compiler_copies, configurations, environments, copy_checks = [], [], {}, {}, []

        def environment(label, root, cargo_home, target):
            retained_names = ("SystemRoot", "WINDIR", "TEMP", "TMP", "COMSPEC", "PATHEXT", "USERPROFILE",
                              "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)",
                              "ProgramW6432", "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS")
            result = {name: value for name, value in os.environ.items() if name.upper() in {item.upper() for item in retained_names}}
            system = Path(os.environ["SystemRoot"])
            result.update({"RUSTC": tools["rustc"]["path"], "CARGO_HOME": str(cargo_home), "CARGO_TARGET_DIR": str(target),
                "CARGO_BUILD_JOBS": "1", "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER": tools["link"]["path"],
                "MUSICALQ_LLVM_BIN": str(LLVM_BIN),
                "PATH": os.pathsep.join(str(path) for path in (RUST_ROOT / "bin", LLVM_BIN, linker.parent,
                                                             Path(tools["git"]["path"]).parent, system / "System32", system)),
                "LIB": os.pathsep.join(str(path) for path in (MSVC_ROOT / "lib/x64", SDK_ROOT / "ucrt/x64", SDK_ROOT / "um/x64"))})
            check_environment(result)
            configurations[label] = configuration_inventory(root, cargo_home)
            environments[label] = result
            return result

        try:
            reference_home, reference_target = (fresh_directory(reference_root / name) for name in ("cargo-home", "target"))
            reference_env = environment("reference", reference_root, reference_home, reference_target)
            _, _, predecessor_command = runner.run("predecessor-validation", [tools["python"]["path"], "scripts/validate_c025.py",
                "--require-independent-review", "--check-git-head"], ROOT, "reference", reference_env)
            stdout, _, controls_command = runner.run("relocation-controls", [tools["python"]["path"], declaration["controls_script"]],
                                                    ROOT, "reference", reference_env)
            controls = json.loads(stdout)
            require(controls["status"] == "C026_RELOCATION_CONTROLS_PASS" and controls["tests_run"] == declaration["control_count"] and
                    controls["failures"] == controls["errors"] == controls["skips"] == 0, "relocation controls failed")
            write_new(attempt / "controls.json", encoded(controls))
            for name, arguments in (("git", ["--version"]), ("rustc", ["-vV"]), ("cargo", ["--version", "--verbose"]),
                                    ("link", ["/?"]), *((name, ["--version"]) for name in ("clang", "lld-link", "llvm-objdump", "llvm-readobj"))):
                stdout, stderr, command = runner.run(f"version-{name}", [tools[name]["path"], *arguments],
                                                    reference_root, "reference", reference_env, timeout=30,
                                                    expected=(1100,) if name == "link" else (0,))
                text = (stdout + stderr).decode("utf-8", "replace")
                if name == "rustc":
                    require("release: 1.90.0\n" in text and f"host: {HOST}\n" in text, "actual Rust host/version differs")
                if name == "cargo":
                    require(text.startswith("cargo 1.90.0 "), "actual Cargo version differs")
                if name in ("clang", "lld-link", "llvm-objdump", "llvm-readobj"):
                    require("22.1.8" in text, "actual audio LLVM version differs")
                if name == "link":
                    admit_link_help(stdout, stderr, command, reference_root)
                tools[name].update({"version_command": command["index"], "version_text": text})
            stdout, _, sysroot_command = runner.run("rust-sysroot", [tools["rustc"]["path"], "--print", "sysroot"],
                                                    reference_root, "reference", reference_env, timeout=30)
            require(Path(stdout.decode().strip()).resolve(strict=True) == RUST_ROOT.resolve(strict=True), "Rust sysroot differs")
            write_new(attempt / "tools.json", encoded(tools))
            cli_sets.append(cli_set("reference", reference_root, reference_cli, runner, reference_env,
                                    historical_bindings=declaration["historical_bindings"], fixture_hashes=declaration["fixture_hashes"]))
            check_copy(reference_copy)
            require(configuration_inventory(reference_root, reference_home) == configurations["reference"], "reference configuration changed")
            original_manifest = member(ROOT, "Cargo.toml").read_bytes()
            new_manifest = alternate_manifest(original_manifest)
            compiler_hashes = {name: sources[name] for name in (*SOURCE_FILES, "rust-toolchain.toml")}
            for label, directory in (("a", "tree-a"), ("b", "tree b with spaces")):
                tree_root = fresh_directory(attempt / directory)
                front_copy = copy_closed(admitted, tree_root / "frontend", frontend_hashes)
                write_new(tree_root / "frontend-copy.json", encoded({**front_copy, "source_receipt_sha256": digest(receipt_path)}))
                compiler_copy = copy_closed(ROOT, tree_root / "compiler", compiler_hashes)
                compiler = tree_root / "compiler"
                write_new(tree_root / "original-Cargo.toml", original_manifest)
                write_new(tree_root / "original-Cargo.lock", member(ROOT, "Cargo.lock").read_bytes())
                write_new(compiler / "Cargo.toml", new_manifest)
                cargo_home, target = (fresh_directory(tree_root / name) for name in ("cargo-home", "target"))
                require(not any(cargo_home.iterdir()) and not any(target.iterdir()), "fresh Cargo namespace not empty")
                child_env = environment(label, compiler, cargo_home, target)
                write_new(tree_root / "before-cargo.json", encoded({"cargo_home_empty": True, "target_empty": True,
                    "configuration_inventory": configurations[label], "environment": child_env,
                    "compiler_copy": compiler_copy, "frontend_copy": front_copy}))
                for name, expected in frontend_hashes.items():
                    require(digest(member(admitted, name)) == expected and digest(member(tree_root / "frontend", name)) == expected,
                            "admitted frontend changed before Cargo")
                _, _, lock_command = runner.run(f"{label}-lock", [tools["cargo"]["path"], "generate-lockfile", "--offline",
                    "--manifest-path", "Cargo.toml"], compiler, label, child_env)
                lock = tomllib.loads((compiler / "Cargo.lock").read_text("utf-8"))
                require(lock == {"version": 4, "package": [{"name": "musicalqcompiler", "version": "0.1.0", "dependencies": ["musicalqlang"]},
                    {"name": "musicalqlang", "version": "0.1.0"}]}, "generated local lock closure differs")
                lock_sha = digest(compiler / "Cargo.lock")
                generated = {"Cargo.toml": {"sha256": sha256(new_manifest).hexdigest(), "bytes": len(new_manifest)},
                             "Cargo.lock": {"sha256": lock_sha, "bytes": plain(compiler / "Cargo.lock").st_size}}
                stdout, _, metadata_command = runner.run(f"{label}-metadata", [tools["cargo"]["path"], "metadata", "--offline",
                    "--locked", "--format-version", "1", "--manifest-path", "Cargo.toml"], compiler, label, child_env)
                metadata_admission = admit_metadata(json.loads(stdout), compiler, tree_root / "frontend", target)
                for name, expected in frontend_hashes.items():
                    require(digest(member(admitted, name)) == expected and digest(member(tree_root / "frontend", name)) == expected,
                            "admitted frontend changed before build")
                _, _, build_command = runner.run(f"{label}-build", [tools["cargo"]["path"], "build", "--release", "--offline",
                    "--locked", "--bin", "audioc", "--target", HOST, "--jobs", "1", "-vv"], compiler, label, child_env, timeout=600)
                executable = target / HOST / "release/audioc.exe"
                plain(executable)
                require(digest(compiler / "Cargo.lock") == lock_sha and (compiler / "Cargo.toml").read_bytes() == new_manifest,
                        "generated manifest/lock changed during build")
                copy_checks.append({"label": label, "stage": "after-build", "command_index": build_command["index"],
                    "compiler": check_copy(compiler_copy, generated), "frontend": check_copy(front_copy)})
                tools["cli-" + label] = {"path": str(executable), "sha256": digest(executable)}
                compiler_copies.append({"label": label, "root": str(tree_root), "compiler": str(compiler),
                    "compiler_source": compiler_copy, "frontend_source": front_copy,
                    "original_manifest": str(tree_root / "original-Cargo.toml"), "original_lock": str(tree_root / "original-Cargo.lock"),
                    "generated_manifest_sha256": sha256(new_manifest).hexdigest(), "generated_lock_sha256": lock_sha,
                    "generated_files": generated,
                    "metadata_admission": metadata_admission, "lock_command": lock_command["index"],
                    "metadata_command": metadata_command["index"], "build_command": build_command["index"],
                    "executable": str(executable), "executable_sha256": digest(executable)})
                cli_sets.append(cli_set(label, tree_root, executable, runner, child_env, prior_sets=tuple(cli_sets),
                                        fixture_hashes=declaration["fixture_hashes"]))
                copy_checks.append({"label": label, "stage": "after-cli", "command_index": runner.commands[-1]["index"],
                    "compiler": check_copy(compiler_copy, generated), "frontend": check_copy(front_copy)})
                require(configuration_inventory(compiler, cargo_home) == configurations[label], "Cargo configuration changed")
            comparisons = [row for cli in cli_sets for row in cli["comparisons"]]
            historical_comparisons = [row for cli in cli_sets for row in cli["historical_comparisons"]]
            waveform_comparisons = [row for cli in cli_sets for row in cli["waveform_comparisons"]]
            require([cli["label"] for cli in cli_sets] == ["reference", "a", "b"] and
                    all([row["id"] for row in cli["positives"]] == [cell["id"] for cell in CELLS] and
                        len(cli["read_only"]) == 12 and len(cli["negatives"]) == 2 for cli in cli_sets) and
                    len(comparisons) == 372 and len(historical_comparisons) == 74 and len(waveform_comparisons) == 48,
                    "actual campaign/comparison population differs")
            for copy in compiler_copies:
                copy_checks.append({"label": copy["label"], "stage": "final", "command_index": runner.commands[-1]["index"],
                    "compiler": check_copy(copy["compiler_source"], copy["generated_files"]),
                    "frontend": check_copy(copy["frontend_source"])})
                require(Path(copy["original_manifest"]).read_bytes() == original_manifest and
                        Path(copy["original_lock"]).read_bytes() == member(ROOT, "Cargo.lock").read_bytes(), "archived original manifests changed")
            check_copy(copy_receipt)
            check_copy(reference_copy)
            for cli in cli_sets:
                check_cli_inputs(Path(cli["root"]), cli["inputs"])
                for cell in cli["positives"]:
                    for info in cell["files"].values():
                        current_artifact(info)
            require(population(ROOT / "src") == {name: sources[name] for name in SOURCE_FILES}, "original compiler source closure changed")
            path_hashes(sources)
            path_hashes(inherited)
            path_hashes(historical)
            path_hashes(historical_inputs)
            path_hashes(checkpoint_hashes)
            require(external_inventory(external_directories) == external, "installed host library identity/population changed")
            check_tools(tools)
            require(digest(ROOT / "CODEX HANDOFF.md") == incoming_handoff, "incoming handoff changed")
            require(digest(receipt_path) == predecessor_record["source_receipt_sha256"], "accepted frontend receipt changed")
            if recovery is not None:
                check_recovery(recovery)
            return {"schema": 1, "decision": "C026", "status": "C026_TWO_TREE_CLI_RELOCATION_PASS",
                "attempt": attempt.relative_to(ROOT).as_posix(), **frozen, "artifact_hashes": population(attempt),
                "source_archive": copy_receipt, "incoming_handoff_sha256": incoming_handoff, "tools": tools,
                "external_libraries": external, "inherited_environment": inherited_environment,
                "configuration_inventories": configurations, "environments": environments, "commands": runner.commands,
                "controls": controls, "predecessor_command": predecessor_command["index"], "controls_command": controls_command["index"],
                "sysroot_command": sysroot_command["index"], "compiler_copies": compiler_copies, "cli_sets": cli_sets,
                "reference_copy": reference_copy, "copy_checks": copy_checks,
                "comparisons": comparisons, "historical_comparisons": historical_comparisons,
                "waveform_comparisons": waveform_comparisons, "positive_cells": 51, "rendered_frames": 24480,
                "read_only_requests": 36, "negative_requests": 6, "relocated_compiler_builds": 2,
                "compiler_sources_changed": False, "frontend_pin_changed": False, "original_manifests_changed": False,
                "default_options_changed": False, "performance_measured": False, "full_regression_reproduced": False}
        except BaseException as error:
            failure = {"schema": 1, "status": "C026_FAILED_RETAINED", "error_type": type(error).__name__,
                       "error": str(error), "commands_completed": len(runner.commands), "source_protocol_repair_required": True}
            if hasattr(error, "inventory"):
                failure["configuration_inventory"] = error.inventory
            write_new(attempt / "failure.json", encoded(failure))
            write_new(attempt / "failed-artifact-hashes.json", encoded(population(attempt)))
            raise

    def retain_failure(entry):
        try:
            return qualify(entry)
        except BaseException as error:
            if recovery is not None:
                check_recovery(recovery)
            attempt = retained_state.get("attempt")
            if attempt is not None and not os.path.lexists(attempt / "failure.json"):
                runner = retained_state.get("runner")
                failure = {"schema": 1, "status": "C026_FAILED_RETAINED", "error_type": type(error).__name__,
                           "error": str(error), "commands_completed": len(runner.commands) if runner else 0,
                           "source_protocol_repair_required": True}
                if hasattr(error, "inventory"):
                    failure["configuration_inventory"] = error.inventory
                write_new(attempt / "failure.json", encoded(failure))
                write_new(attempt / "failed-artifact-hashes.json", encoded(population(attempt)))
            raise

    result = entry.run(retain_failure)
    print(json.dumps({"status": result["status"], "positive_cells": result["positive_cells"],
                      "rendered_frames": result["rendered_frames"], "performance_measured": False}))


if __name__ == "__main__":
    main()
