import argparse
import ctypes as C
import hashlib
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
import traceback


P = Path(r'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler')
SELF = P / 'scripts/c083_validate.py'
H = P / 'artifacts/development-C083'
PD = P / 'docs/development/C083'
A = P / 'artifacts/checkpoint-C083-01'
B = P / 'artifacts/build-C083-01'
T = P / 'artifacts/temp-C083-01'
BASELINES = H / 'baselines'
FREEZE = PD / 'SOURCE_FREEZE_01.json'
REVIEW = PD / 'SOURCE_REVIEW_01.md'
OLD_FREEZE = P / 'artifacts/development-C075/SOURCE_FREEZE_01.json'
TARGET = 'c083_llvm_completion'
EXPECTED_RESET = 1793293898
REQUIRED_C = 96288217021
REQUIRED_D = 4 * 1024**3
MIN_AVAILABLE_RAM = 8 * 1024**3
JOB_MEMORY = 4 * 1024**3
JOB_PROCESSES = 16
STREAM_CAP = 2 * 1024**2
COMMAND_SECONDS = 180
CLEANUP_SECONDS = 5
POLL_SECONDS = .2
GIT_BASELINE = 146970262
GIT_CAP = 32 * 1024**2


def need(ok, reason):
    if not ok:
        raise ValueError('C083 validation refused: ' + reason)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as source:
        for block in iter(lambda: source.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def read(path):
    raw = Path(path).read_bytes()
    need(len(raw) <= 2 * 1024**2, 'bounded JSON ' + str(path))
    return json.loads(raw)


def save(path, value):
    with Path(path).open('xb') as destination:
        destination.write((json.dumps(value, sort_keys=True, indent=2) + '\n').encode())


def bound(path):
    return {'path': str(path), 'sha256': sha(path)}


def ordinary(path, directory=False):
    path = Path(path)
    need(path.is_absolute(), 'absolute path ' + str(path))
    for ancestor in reversed(path.parents):
        info = ancestor.lstat()
        need(stat.S_ISDIR(info.st_mode) and not info.st_file_attributes & 0x400,
             'ordinary ancestor ' + str(ancestor))
    info = path.lstat()
    need(not info.st_file_attributes & 0x400 and
         (stat.S_ISDIR(info.st_mode) if directory else stat.S_ISREG(info.st_mode)),
         'ordinary path ' + str(path))


def inventory(root, nested_streams=False):
    root = Path(root)
    if not root.exists():
        return {'path': str(root), 'files': 0, 'entries': 0, 'bytes': 0,
                'nested_stream_overflows': []}
    ordinary(root, True)
    count = entries = size = vanished = 0
    names = set()
    overflow = []
    for directory, dirs, files in os.walk(root, followlinks=False):
        for name in dirs + files:
            path = Path(directory) / name
            try:
                info = path.lstat()
            except FileNotFoundError:
                vanished += 1
                continue
            relative = path.relative_to(root).as_posix()
            need(relative.casefold() not in names and not info.st_file_attributes & 0x400,
                 'ordinary unique resource member ' + str(path))
            names.add(relative.casefold())
            entries += 1
            need(entries <= 100000, 'resource entry bound ' + str(root))
            if stat.S_ISREG(info.st_mode):
                count += 1
                size += info.st_size
                if nested_streams and name.endswith(('.stdout.bin', '.stderr.bin')) and info.st_size > STREAM_CAP:
                    overflow.append({'path': str(path), 'bytes': info.st_size})
            else:
                need(stat.S_ISDIR(info.st_mode), 'regular resource member ' + str(path))
    return {'path': str(root), 'files': count, 'entries': entries, 'bytes': size,
            'nested_stream_overflows': overflow, 'vanished_during_nonatomic_sample': vanished}


def namespace(root):
    ordinary(root, True)
    result = []
    aliases = set()
    for directory, dirs, files in os.walk(root, followlinks=False):
        for name in dirs + files:
            path = Path(directory) / name
            info = path.lstat()
            relative = path.relative_to(root).as_posix()
            need(not info.st_file_attributes & 0x400 and relative.casefold() not in aliases,
                 'ordinary source namespace member ' + str(path))
            aliases.add(relative.casefold())
            if name in files:
                need(stat.S_ISREG(info.st_mode), 'regular source member')
                result.append(relative)
            else:
                need(stat.S_ISDIR(info.st_mode), 'source directory')
            need(len(aliases) <= 10000, 'bounded source namespace')
    return sorted(result)


def admission(review_sha):
    need(sys.flags.isolated and sys.flags.ignore_environment and sys.flags.dont_write_bytecode,
         'launch pinned Python with -I -E -B')
    need(os.name == 'nt' and struct.calcsize('P') == 8 and SELF == Path(__file__).resolve(),
         'fixed Windows x64 runner')
    need(re.fullmatch('[0-9a-f]{64}', review_sha) is not None and sha(REVIEW) == review_sha,
         'independent source review identity')
    text = REVIEW.read_text(encoding='utf-8')
    raw = FREEZE.read_bytes()
    freeze_sha = hashlib.sha256(raw).hexdigest()
    need(len(raw) <= 2 * 1024**2 and 'Status: C083_SOURCE_ACCEPTED' in text and freeze_sha in text,
         'accepted review binds current freeze')
    frozen = json.loads(raw)
    need(type(frozen.get('sources')) is dict and 1 <= len(frozen['sources']) <= 2000,
         'bounded frozen source map')
    need(frozen.get('runner_sha256') == frozen['sources'].get(str(SELF)) == sha(SELF),
         'reviewed runner identity')
    need(str(OLD_FREEZE) in frozen['sources'] and sha(OLD_FREEZE) == frozen['sources'][str(OLD_FREEZE)],
         'authenticated C075 environment definition')
    frozen['_freeze_sha256'] = freeze_sha
    frozen['_review_sha256'] = review_sha
    return frozen


def source_check(frozen):
    need(sha(FREEZE) == frozen['_freeze_sha256'], 'unchanged freeze bytes')
    need(sha(REVIEW) == frozen['_review_sha256'], 'unchanged accepted review bytes')
    seen = set()
    for path, digest in frozen['sources'].items():
        need(type(path) is str and type(digest) is str and re.fullmatch('[0-9a-f]{64}', digest),
             'source hash shape')
        ordinary(path)
        need(path.casefold() not in seen and sha(path) == digest, 'frozen physical source ' + path)
        seen.add(path.casefold())
    old = read(OLD_FREEZE)
    need(frozen['tools'] == old['tools'], 'unchanged eight C075 tool identities')
    for path, digest in frozen['tools'].items():
        need(frozen['sources'].get(path) == digest, 'tool belongs to current physical closure')
    frontend = P / '.tools/cargo/git/checkouts/completion-v001-03-8ae31609c061a819/5555187'
    roots = frozen['source_namespaces']
    need(type(roots) is dict and {str(P / name) for name in ('src', 'tests', 'examples')} |
         {str(frontend / 'src')} <= set(roots), 'all-target compiler namespaces')
    for root, expected in roots.items():
        need(type(expected) is list and expected == sorted(set(expected)) and namespace(Path(root)) == expected,
             'exact source namespace ' + root)
        for relative in expected:
            need(str(Path(root) / relative) in frozen['sources'], 'namespace member is hash pinned')
    optional = frozen['optional_configuration_presence']
    required_optional = {P / 'build.rs', frontend / 'build.rs', frontend / 'Cargo.lock',
                         frontend / '.cargo/config', frontend / '.cargo/config.toml'}
    cargo_home = Path(old['environment']['CARGO_HOME'])
    required_optional.update((cargo_home / 'config', cargo_home / 'config.toml'))
    for ancestor in (P, *P.parents):
        required_optional.update((ancestor / '.cargo/config', ancestor / '.cargo/config.toml'))
    need({str(path) for path in required_optional} <= set(optional), 'complete scoped Cargo configuration set')
    for path, expected in optional.items():
        present = Path(path).exists()
        need((expected is None and not present) or
             (type(expected) is str and present and sha(path) == expected == frozen['sources'].get(path)),
             'optional configuration presence/hash ' + path)
    for path in [P / 'Cargo.toml', P / 'Cargo.lock', frontend / 'Cargo.toml']:
        need(str(path) in frozen['sources'], 'manifest is pinned ' + str(path))
    for path in frozen['sources']:
        current = Path(path)
        if current.suffix == '.rs' and any(current.is_relative_to(Path(root)) for root in roots):
            text = current.read_text(encoding='utf-8')
            includes = re.findall(r'include(?:_(?:str|bytes))?!\s*\(\s*"([^"\n]+)"', text)
            includes += re.findall(r'#\s*\[\s*path\s*=\s*"([^"\n]+)"\s*\]', text)
            for relative in includes:
                need(str((current.parent / relative).resolve()) in frozen['sources'],
                     'static Rust source dependency is pinned')
    return {'sources': len(frozen['sources']), 'tools': len(frozen['tools']),
            'freeze_sha256': frozen['_freeze_sha256'], 'source_namespaces': len(roots)}


class Usage:
    def __init__(self, path):
        self.path = path
        ordinary(path)
        self.digest = sha(path)
        self.context = read(path)
        self.last_clock = 0

    def check(self):
        need(sha(self.path) == self.digest, 'immutable actual usage context')
        context = self.context
        need(context.get('ordinary_usage_allowed') is True and context.get('expected_reset') == EXPECTED_RESET,
             'actual ordinary usage and expected reset')
        usage = context.get('usage')
        need(type(usage) is dict and all(type(usage.get(k)) is int for k in ('observed_at', 'reset')),
             'integer actual clock/reset fields')
        raw = context.get('raw_tool_result')
        need(type(raw) is dict and raw.get('ordinaryUsageAllowed') is True,
             'actual usage tool agrees with ordinary permission')
        limits = raw.get('rateLimitsByLimitId', {}).get('codex') or raw.get('rateLimits')
        need(type(limits) is dict and type(limits.get('primary')) is dict and
             limits['primary'].get('resetsAt') == usage['reset'] == EXPECTED_RESET,
             'actual usage tool reset binding')
        now = int(time.time())
        need(now >= self.last_clock and 0 <= now - usage['observed_at'] <= 300 and now < usage['reset'],
             'fresh unexpired usage context and nondecreasing clock')
        self.last_clock = now
        return {'context': bound(self.path), 'ordinary_usage_allowed': True, 'checked_at': now,
                'observed_at': usage['observed_at'], 'reset': usage['reset'],
                'age_seconds': now - usage['observed_at'], 'remaining_percentage_floor': None}


DWORD, WORD, HANDLE, PTR, SIZE = C.c_uint32, C.c_uint16, C.c_void_p, C.c_void_p, C.c_size_t


class Security(C.Structure):
    _fields_ = [('length', DWORD), ('descriptor', PTR), ('inherit', C.c_int32)]


class Startup(C.Structure):
    _fields_ = [('cb', DWORD), ('reserved', C.c_wchar_p), ('desktop', C.c_wchar_p),
                ('title', C.c_wchar_p)] + [(name, DWORD) for name in
                ('x', 'y', 'width', 'height', 'columns', 'rows', 'fill', 'flags')] + [
                ('show', WORD), ('reserved_bytes', WORD), ('reserved_pointer', PTR),
                ('stdin', HANDLE), ('stdout', HANDLE), ('stderr', HANDLE)]


class StartupEx(C.Structure):
    _fields_ = [('startup', Startup), ('attributes', PTR)]


class ProcessInfo(C.Structure):
    _fields_ = [('process', HANDLE), ('thread', HANDLE), ('pid', DWORD), ('tid', DWORD)]


class BasicLimit(C.Structure):
    _fields_ = [('process_time', C.c_int64), ('job_time', C.c_int64), ('flags', DWORD),
                ('min_working_set', SIZE), ('max_working_set', SIZE), ('active_limit', DWORD),
                ('affinity', SIZE), ('priority', DWORD), ('scheduling', DWORD)]


class ExtendedLimit(C.Structure):
    _fields_ = [('basic', BasicLimit), ('io', C.c_uint64 * 6), ('process_memory', SIZE),
                ('job_memory', SIZE), ('peak_process_memory', SIZE), ('peak_job_memory', SIZE)]


class Accounting(C.Structure):
    _fields_ = [('times', C.c_int64 * 4), ('page_faults', DWORD), ('total_processes', DWORD),
                ('active_processes', DWORD), ('terminated_processes', DWORD)]


class ProcessIds(C.Structure):
    _fields_ = [('assigned', DWORD), ('count', DWORD), ('ids', SIZE * JOB_PROCESSES)]


class MemoryStatus(C.Structure):
    _fields_ = [('length', DWORD), ('load', DWORD)] + [(name, C.c_uint64) for name in
                ('total_physical', 'available_physical', 'total_pagefile', 'available_pagefile',
                 'total_virtual', 'available_virtual', 'available_extended_virtual')]


class ProcessMemory(C.Structure):
    _fields_ = [('length', DWORD), ('faults', DWORD)] + [(name, SIZE) for name in
                ('peak_working_set', 'working_set', 'peak_paged', 'paged', 'peak_nonpaged',
                 'nonpaged', 'pagefile', 'peak_pagefile', 'private')]


class Windows:
    def __init__(self):
        need((C.sizeof(Startup), C.sizeof(StartupEx), C.sizeof(ExtendedLimit),
              C.sizeof(MemoryStatus), C.sizeof(ProcessMemory)) == (104, 112, 144, 64, 80),
             'Windows AMD64 ABI structures')
        self.k = C.WinDLL('kernel32.dll', use_last_error=True, winmode=0x800)
        signatures = {
            'CreateJobObjectW': ([PTR, C.c_wchar_p], HANDLE),
            'SetInformationJobObject': ([HANDLE, C.c_int, PTR, DWORD], C.c_int),
            'QueryInformationJobObject': ([HANDLE, C.c_int, PTR, DWORD, PTR], C.c_int),
            'AssignProcessToJobObject': ([HANDLE, HANDLE], C.c_int),
            'TerminateJobObject': ([HANDLE, DWORD], C.c_int),
            'TerminateProcess': ([HANDLE, DWORD], C.c_int),
            'CreatePipe': ([C.POINTER(HANDLE), C.POINTER(HANDLE), C.POINTER(Security), DWORD], C.c_int),
            'SetHandleInformation': ([HANDLE, DWORD, DWORD], C.c_int),
            'CreateFileW': ([C.c_wchar_p, DWORD, DWORD, C.POINTER(Security), DWORD, DWORD, HANDLE], HANDLE),
            'InitializeProcThreadAttributeList': ([PTR, DWORD, DWORD, C.POINTER(SIZE)], C.c_int),
            'UpdateProcThreadAttribute': ([PTR, DWORD, SIZE, PTR, SIZE, PTR, PTR], C.c_int),
            'DeleteProcThreadAttributeList': ([PTR], None),
            'CreateProcessW': ([C.c_wchar_p, C.c_wchar_p, PTR, PTR, C.c_int, DWORD, PTR,
                                C.c_wchar_p, C.POINTER(StartupEx), C.POINTER(ProcessInfo)], C.c_int),
            'ResumeThread': ([HANDLE], DWORD),
            'WaitForSingleObject': ([HANDLE, DWORD], DWORD),
            'GetExitCodeProcess': ([HANDLE, C.POINTER(DWORD)], C.c_int),
            'PeekNamedPipe': ([HANDLE, PTR, DWORD, PTR, C.POINTER(DWORD), PTR], C.c_int),
            'ReadFile': ([HANDLE, PTR, DWORD, C.POINTER(DWORD), PTR], C.c_int),
            'CloseHandle': ([HANDLE], C.c_int),
            'GlobalMemoryStatusEx': ([C.POINTER(MemoryStatus)], C.c_int),
            'GetCurrentProcess': ([], HANDLE),
            'OpenProcess': ([DWORD, C.c_int, DWORD], HANDLE),
            'K32GetProcessMemoryInfo': ([HANDLE, C.POINTER(ProcessMemory), DWORD], C.c_int),
        }
        for name, (arguments, result) in signatures.items():
            function = getattr(self.k, name)
            function.argtypes, function.restype = arguments, result

    def checked(self, value):
        if not value:
            raise C.WinError(C.get_last_error())
        return value

    def process_memory(self, handle):
        info = ProcessMemory()
        info.length = C.sizeof(info)
        self.checked(self.k.K32GetProcessMemoryInfo(handle, C.byref(info), C.sizeof(info)))
        return {'working_set_bytes': info.working_set, 'peak_working_set_bytes': info.peak_working_set,
                'private_bytes': info.private}

    def memory(self):
        info = MemoryStatus()
        info.length = C.sizeof(info)
        self.checked(self.k.GlobalMemoryStatusEx(C.byref(info)))
        return {'total_physical_bytes': info.total_physical,
                'available_physical_bytes': info.available_physical,
                'available_commit_bytes': info.available_pagefile,
                'runner': self.process_memory(self.k.GetCurrentProcess())}


class Job:
    def __init__(self, windows):
        self.w = windows
        self.k = windows.k
        self.handles = {}
        self.assigned = self.created = self.resumed = False
        self.pid = None

    def close_one(self, name):
        handle = self.handles.get(name)
        if handle:
            self.w.checked(self.k.CloseHandle(handle))
            del self.handles[name]

    def start(self, argv, environment):
        self.handles['job'] = self.w.checked(self.k.CreateJobObjectW(None, None))
        limits = ExtendedLimit()
        limits.basic.flags = 0x2000 | 0x8 | 0x200
        limits.basic.active_limit = JOB_PROCESSES
        limits.job_memory = JOB_MEMORY
        self.w.checked(self.k.SetInformationJobObject(self.handles['job'], 9, C.byref(limits), C.sizeof(limits)))
        security = Security(C.sizeof(Security), None, True)
        for name in ('stdout', 'stderr'):
            read_end, write_end = HANDLE(), HANDLE()
            self.w.checked(self.k.CreatePipe(C.byref(read_end), C.byref(write_end), C.byref(security), 4096))
            self.handles[name], self.handles[name + '_write'] = read_end.value, write_end.value
            self.w.checked(self.k.SetHandleInformation(read_end, 1, 0))
        stdin = self.k.CreateFileW('NUL', 0x80000000, 3, C.byref(security), 3, 0x80, None)
        need(stdin != PTR(-1).value, 'child NUL stdin')
        self.handles['stdin'] = stdin
        size = SIZE()
        C.set_last_error(0)
        need(not self.k.InitializeProcThreadAttributeList(None, 1, 0, C.byref(size)) and
             C.get_last_error() == 122 and size.value > 0, 'explicit handle-list sizing')
        storage = C.create_string_buffer(size.value)
        self.w.checked(self.k.InitializeProcThreadAttributeList(storage, 1, 0, C.byref(size)))
        try:
            inherited = (HANDLE * 3)(stdin, self.handles['stdout_write'], self.handles['stderr_write'])
            self.w.checked(self.k.UpdateProcThreadAttribute(storage, 0, 0x20002, inherited,
                                                            C.sizeof(inherited), None, None))
            startup = StartupEx()
            startup.startup.cb = C.sizeof(startup)
            startup.startup.flags = 0x100 | 1
            startup.startup.stdin, startup.startup.stdout, startup.startup.stderr = inherited
            startup.attributes = C.cast(storage, PTR)
            command = C.create_unicode_buffer(subprocess.list2cmdline(argv))
            block = C.create_unicode_buffer('\0'.join(k + '=' + environment[k]
                                                     for k in sorted(environment, key=str.upper)) + '\0\0')
            process = ProcessInfo()
            self.w.checked(self.k.CreateProcessW(argv[0], command, None, None, True, 0x08080404,
                                                 block, str(P), C.byref(startup), C.byref(process)))
            self.handles['process'], self.handles['thread'] = process.process, process.thread
            self.created, self.pid = True, process.pid
            self.w.checked(self.k.AssignProcessToJobObject(self.handles['job'], process.process))
            self.assigned = True
            for name in ('stdout_write', 'stderr_write', 'stdin'):
                self.close_one(name)
            need(self.k.ResumeThread(process.thread) == 1, 'resume exactly one suspended primary thread')
            self.resumed = True
            self.close_one('thread')
        finally:
            self.k.DeleteProcThreadAttributeList(storage)

    def poll(self):
        if 'process' not in self.handles:
            return None
        wait = self.k.WaitForSingleObject(self.handles['process'], 0)
        if wait == 258:
            return None
        need(wait == 0, 'query child process status')
        code = DWORD()
        self.w.checked(self.k.GetExitCodeProcess(self.handles['process'], C.byref(code)))
        return code.value

    def active(self):
        if 'job' not in self.handles:
            return 0
        info = Accounting()
        self.w.checked(self.k.QueryInformationJobObject(self.handles['job'], 1, C.byref(info), C.sizeof(info), None))
        return info.active_processes

    def accounting(self):
        if 'job' not in self.handles:
            return {'active_processes': 0}
        info = Accounting()
        self.w.checked(self.k.QueryInformationJobObject(self.handles['job'], 1, C.byref(info), C.sizeof(info), None))
        limits = ExtendedLimit()
        self.w.checked(self.k.QueryInformationJobObject(self.handles['job'], 9, C.byref(limits), C.sizeof(limits), None))
        ids = ProcessIds()
        self.w.checked(self.k.QueryInformationJobObject(self.handles['job'], 3, C.byref(ids), C.sizeof(ids), None))
        need(ids.count <= JOB_PROCESSES, 'bounded active Job process list')
        processes = []
        for pid in ids.ids[:ids.count]:
            handle = self.k.OpenProcess(0x00100000 | 0x1000 | 0x10, False, pid)
            if not handle:
                error = C.get_last_error()
                need(error == 87, 'query active child memory')
                processes.append({'pid': pid, 'exited_during_memory_sample': True})
                continue
            try:
                try:
                    processes.append({'pid': pid, **self.w.process_memory(handle)})
                except OSError:
                    need(self.k.WaitForSingleObject(handle, 0) == 0,
                         'live child memory sample unavailable')
                    processes.append({'pid': pid, 'exited_during_memory_sample': True})
            finally:
                self.w.checked(self.k.CloseHandle(handle))
        return {'active_processes': info.active_processes, 'total_processes': info.total_processes,
                'peak_job_committed_bytes': limits.peak_job_memory, 'process_memory': processes}

    def drain(self, name, maximum):
        if name not in self.handles:
            return b''
        available = DWORD()
        if not self.k.PeekNamedPipe(self.handles[name], None, 0, None, C.byref(available), None):
            if C.get_last_error() == 109:
                return b''
            raise C.WinError(C.get_last_error())
        size = min(available.value, maximum)
        if not size:
            return b''
        data, actual = C.create_string_buffer(size), DWORD()
        self.w.checked(self.k.ReadFile(self.handles[name], data, size, C.byref(actual), None))
        return data.raw[:actual.value]

    def cleanup(self):
        errors, terminated = [], False
        try:
            if self.created:
                if self.assigned:
                    if self.active():
                        self.w.checked(self.k.TerminateJobObject(self.handles['job'], 0xC083))
                        terminated = True
                elif self.poll() is None:
                    self.w.checked(self.k.TerminateProcess(self.handles['process'], 0xC083))
                    terminated = True
                end = time.monotonic() + CLEANUP_SECONDS
                while time.monotonic() < end:
                    if self.poll() is not None and (not self.assigned or not self.active()):
                        break
                    time.sleep(.01)
                need(self.poll() is not None and
                     (not self.assigned or not self.active()), 'bounded process-tree cleanup')
        except BaseException:
            errors.append(traceback.format_exc())
        return {'tree_termination_requested': terminated, 'cleanup_verified': not errors, 'errors': errors}

    def close(self):
        errors = []
        for name in ('job', 'thread', 'stdin', 'stdout_write', 'stderr_write', 'stdout', 'stderr', 'process'):
            try:
                self.close_one(name)
            except BaseException:
                errors.append(traceback.format_exc())
        return errors


def resources(windows, job=None, include_git=False):
    output = [inventory(root, True) for root in (H, PD, A)]
    build, temporary = inventory(B), inventory(T)
    memory = windows.memory()
    sample = {'observed_at': int(time.time()), 'free_c_bytes': shutil.disk_usage('C:\\').free,
              'free_d_bytes': shutil.disk_usage('D:\\').free, 'required_c_bytes': REQUIRED_C,
              'required_d_bytes': REQUIRED_D, 'available_ram_minimum_bytes': MIN_AVAILABLE_RAM,
              'memory': memory, 'output': output, 'build': build, 'temporary': temporary,
              'output_cap_bytes': 64 * 1024**2, 'build_cap_bytes': 2 * 1024**3,
              'temporary_cap_bytes': 64 * 1024**2, 'errors': [],
              'disk_and_nested_file_caps_are_polled_observations_not_OS_quotas': True}
    errors = sample['errors']
    if sample['free_c_bytes'] < REQUIRED_C or sample['free_d_bytes'] < REQUIRED_D:
        errors.append('free disk below unchanged inherited holds plus C083 additions')
    if memory['available_physical_bytes'] < MIN_AVAILABLE_RAM:
        errors.append('available physical RAM below C083 minimum')
    if sum(row['bytes'] for row in output) > sample['output_cap_bytes']:
        errors.append('C083 combined output exceeds cap')
    if build['bytes'] > sample['build_cap_bytes'] or temporary['bytes'] > sample['temporary_cap_bytes']:
        errors.append('C083 build or temporary cap exceeded')
    if any(row['nested_stream_overflows'] for row in output):
        errors.append('nested tool stream exceeds observed per-file cap')
    if job is not None:
        sample['job'] = job.accounting()
        if sample['job'].get('peak_job_committed_bytes', 0) > JOB_MEMORY:
            errors.append('Job committed memory exceeds limit')
    if include_git:
        git = inventory(P / '.git')
        sample['git'] = {'bytes': git['bytes'], 'baseline_bytes': GIT_BASELINE,
                         'growth_bytes': git['bytes'] - GIT_BASELINE, 'cap_bytes': GIT_CAP}
        if not 0 <= git['bytes'] - GIT_BASELINE <= GIT_CAP:
            errors.append('unchanged cumulative Git growth cap exceeded')
    return sample


def checked_resources(windows, label):
    sample = resources(windows, include_git=True)
    save(H / (label + '.resources.json'), sample)
    need(not sample['errors'], '; '.join(sample['errors']))
    return sample


def command(argv, environment, label, windows, usage, frozen):
    need(all(type(arg) is str and arg and '\0' not in arg for arg in argv), 'explicit compiler argv')
    source = source_check(frozen)
    before = checked_resources(windows, label + '-before')
    permission = usage.check()
    image = bound(argv[0])
    stem = A / label
    save(str(stem) + '.invocation.json', {'argv': argv, 'cwd': str(P), 'environment': environment,
         'timeout_seconds': COMMAND_SECONDS, 'cleanup_seconds': CLEANUP_SECONDS,
         'continuous_combined_stdio_cap_bytes': STREAM_CAP, 'nested_stream_observed_per_file_cap': STREAM_CAP,
         'nested_file_polling_may_overshoot': True, 'job_process_limit': JOB_PROCESSES,
         'job_committed_memory_limit': JOB_MEMORY, 'source_check': source, 'usage': permission,
         'resources_before': before, 'executable': image, 'generated_DSP_executions': 0})
    child = Job(windows)
    started = time.monotonic()
    observed = captured = 0
    timed_out = overflow = False
    error = None
    result_code = None
    launch_gate = None
    last_sample = before
    polls = 0
    with Path(str(stem) + '.stdout').open('xb') as stdout, Path(str(stem) + '.stderr').open('xb') as stderr:
        streams = {'stdout': stdout, 'stderr': stderr}
        try:
            need(sha(argv[0]) == image['sha256'], 'same admitted compiler/test executable before creation')
            launch_gate = usage.check()
            child.start(argv, environment)
            next_poll = time.monotonic()
            while True:
                for name, destination in streams.items():
                    block = child.drain(name, min(65536, STREAM_CAP - captured + 1))
                    observed += len(block)
                    remaining = STREAM_CAP - captured
                    destination.write(block[:remaining])
                    captured += min(len(block), remaining)
                    destination.flush()
                    if observed > STREAM_CAP:
                        overflow = True
                        raise RuntimeError('continuous compiler stdio cap exceeded; bounded prefix retained')
                if time.monotonic() - started >= COMMAND_SECONDS:
                    timed_out = True
                    raise TimeoutError('bounded compiler command deadline expired')
                if time.monotonic() >= next_poll:
                    last_sample = resources(windows, child)
                    polls += 1
                    need(not last_sample['errors'], '; '.join(last_sample['errors']))
                    usage.check()
                    next_poll = time.monotonic() + POLL_SECONDS
                result_code = child.poll()
                if result_code is not None and child.active() == 0:
                    break
                time.sleep(.01)
        except BaseException:
            error = traceback.format_exc()
        finally:
            cleanup = child.cleanup()
            try:
                for name, destination in streams.items():
                    while captured <= STREAM_CAP:
                        block = child.drain(name, min(65536, STREAM_CAP - captured + 1))
                        if not block:
                            break
                        observed += len(block)
                        destination.write(block[:STREAM_CAP - captured])
                        captured += min(len(block), STREAM_CAP - captured)
                        if observed > STREAM_CAP:
                            overflow = True
                            if error is None:
                                error = 'compiler stdio overflow while draining final available bytes'
                            break
                if child.created:
                    result_code = child.poll()
            except BaseException:
                if error is None:
                    error = traceback.format_exc()
            close_errors = child.close()
    result = {'exit_code': result_code, 'elapsed_seconds': time.monotonic() - started,
              'created': child.created, 'assigned_before_resume': child.assigned,
              'resumed': child.resumed, 'process_id': child.pid, 'timed_out': timed_out,
              'stdio_overflow': overflow, 'stdout_bytes': Path(str(stem) + '.stdout').stat().st_size,
              'stderr_bytes': Path(str(stem) + '.stderr').stat().st_size,
              'observed_stdio_bytes': observed, 'captured_stdio_bytes': captured,
              'error': error, 'cleanup': cleanup, 'handle_close_errors': close_errors,
              'last_resource_sample': last_sample, 'resource_polls': polls,
              'launch_gate': launch_gate,
              'resources_polled_soft_disk_and_nested_stream_caps': True,
              'RAM_job_limit_is_OS_enforced': True, 'generated_DSP_executions': 0}
    save(str(stem) + '.result.json', result)
    need(error is None and result_code == 0 and cleanup['cleanup_verified'] and not close_errors,
         'compiler command failed; raw invocation/captures/result retained: ' + label)
    return Path(str(stem) + '.stdout').read_bytes()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--usage-context', type=Path, required=True)
    parser.add_argument('--source-review-sha256', required=True)
    args = parser.parse_args()
    frozen = admission(args.source_review_sha256)
    ordinary(H, True)
    save(H / 'VALIDATE_ATTEMPT_01.json', {'runner': bound(SELF), 'source_review': bound(REVIEW),
         'source_freeze': bound(FREEZE), 'usage_context': bound(args.usage_context),
         'started_at': int(time.time()), 'unchanged_retry_authorized': False,
         'generated_DSP_executions': 0})
    error = None
    checks = {}
    failures = []
    windows = None
    usage = None
    outcome = None
    try:
        source_check(frozen)
        windows = Windows()
        usage = Usage(args.usage_context)
        old = read(OLD_FREEZE)
        env = dict(old['environment'])
        env.update(CARGO_TARGET_DIR=str(B), TEMP=str(T), TMP=str(T),
                   MUSICALQ_TEST_ARTIFACT_ROOT=str(A / 'tests'), C083_BASELINES=str(BASELINES))
        need(env['CARGO_BUILD_JOBS'] == '1' and env['CARGO_INCREMENTAL'] == '0' and
             not any(key in env for key in ('RUSTC_WRAPPER', 'RUSTC_WORKSPACE_WRAPPER',
                                            'CARGO_ENCODED_RUSTFLAGS', 'CCC_OVERRIDE_OPTIONS', 'LINK', '_LINK_')),
             'reviewed single-job nonincremental environment')
        need(len({key.upper() for key in env}) == len(env) and all('\0' not in key + value for key, value in env.items()),
             'unambiguous explicit child environment')
        usage.check()
        checked_resources(windows, 'preflight')
        need(not any(root.exists() for root in (A, B, T)), 'new output/build/temp roots only')
        for root in (A, B, T):
            root.mkdir()
        (A / 'tests').mkdir()
        argv = [old['argv'][0], 'test', '--offline', '--locked', '--all-targets', '--no-run', '--message-format=json']
        raw = command(argv, env, 'cargo', windows, usage, frozen)
        messages = [json.loads(line) for line in raw.splitlines() if line.strip()]
        artifacts = [row for row in messages if row.get('reason') == 'compiler-artifact']
        target_inventory = [{'name': row['target']['name'], 'kind': row['target']['kind'],
                             'source_path': row['target']['src_path'],
                             'test_profile': row.get('profile', {}).get('test'),
                             'executable': row.get('executable'), 'filenames': row['filenames']}
                            for row in artifacts]
        save(A / 'CARGO_TARGETS_01.json', {'targets': target_inventory,
             'all_targets_no_run': True, 'test_and_example_executions_by_compile_command': 0,
             'dependency_build_scripts_and_compiler_tools_may_execute': True})
        expected_examples = sorted(Path(name).stem for name in frozen['source_namespaces'][str(P / 'examples')]
                                   if Path(name).parent == Path('.') and Path(name).suffix == '.rs')
        example_rows = [row for row in target_inventory if 'example' in row['kind']]
        need(len(expected_examples) == len(example_rows) == 6 and
             sorted(row['name'] for row in example_rows) == expected_examples,
             'Cargo actually reports the six frozen example targets')
        for row in example_rows:
            need(Path(row['source_path']).resolve() == (P / 'examples' / (row['name'] + '.rs')).resolve(),
                 'compiled example source identity')
            for filename in row['filenames']:
                ordinary(filename)
                need(Path(filename).resolve().is_relative_to(B.resolve()), 'new example outputs stay in C083 build root')
        executables = [row['executable'] for row in messages if row.get('reason') == 'compiler-artifact'
                       and row.get('target', {}).get('name') == TARGET and row.get('profile', {}).get('test')
                       and row.get('executable')]
        need(len(executables) == 1, 'one Cargo-reported selected integration test executable')
        executable = Path(executables[0])
        ordinary(executable)
        need(executable.resolve().is_relative_to(B.resolve()) and executable.suffix.lower() == '.exe',
             'new admitted test executable under C083 build root')
        save(A / 'TEST_EXECUTABLE_01.json', bound(executable))
        raw = command([str(executable), '--test-threads=1', '--nocapture'], env, 'tests', windows, usage, frozen)
        counts = re.findall(rb'^test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;', raw, re.M)
        expected = len(re.findall(r'^\s*#\[test\]', (P / 'tests/c083_llvm_completion.rs').read_text(encoding='utf-8'), re.M))
        need(expected > 0 and counts == [str(expected).encode()], 'all selected source-declared tests passed')
        outcome = {'status': 'C083_SOURCE_IR_OBJECT_TESTS_PASS', 'test_target': TARGET,
                   'test_methods': expected, 'cargo_all_targets_no_run': True,
                   'compiled_example_count': 6, 'compiled_examples': example_rows,
                   'compiled_target_inventory': bound(A / 'CARGO_TARGETS_01.json'),
                   'unselected_test_harnesses_and_examples_compiled_not_executed': True,
                   'only_selected_rust_test_harness_ran': True,
                   'nested_compiler_and_CLI_tool_provenance': 'Retained invocation/result/stream files under tests; not additional Rust test harnesses or generated DSP execution',
                   'generated_DSP_executions': 0,
                   'linked_image_admission': False, 'machine_semantic_admission': False,
                   'runtime_DSP_evidence': False, 'source_freeze_sha256': sha(FREEZE),
                   'source_review_sha256': sha(REVIEW)}
    except BaseException:
        error = traceback.format_exc()
    finally:
        actions = [('sources', lambda: source_check(frozen))]
        if usage is not None:
            actions.append(('usage', usage.check))
        else:
            failures.append({'check': 'usage', 'error': 'Actual usage context could not be initialized'})
        if windows is not None:
            actions.append(('resources', lambda: checked_resources(windows, 'postflight')))
        else:
            failures.append({'check': 'resources', 'error': 'Windows resource provider was not initialized'})
        for name, action in actions:
            try:
                checks[name] = action()
            except BaseException:
                failures.append({'check': name, 'error': traceback.format_exc()})
        save(H / 'VALIDATE_POSTCHECK_01.json', {'action_error': error, 'errors': failures, 'checks': checks})
    if error or failures:
        save(H / 'VALIDATE_FAILED_01.json', {'action_error': error, 'postcheck_errors': failures,
             'partial_evidence_preserved': True, 'unchanged_retry_authorized': False,
             'generated_DSP_executions': 0})
        raise RuntimeError('C083 validation failed; preserve evidence before a changed successor')
    outcome['postcheck'] = bound(H / 'VALIDATE_POSTCHECK_01.json')
    outcome['artifacts'] = {path.relative_to(A).as_posix(): sha(path) for path in A.rglob('*') if path.is_file()}
    save(A / 'RECEIPT_01.json', outcome)
    print('C083 all-target compilation and selected source/IR/object tests passed; zero generated DSP executions')


if __name__ == '__main__':
    main()
