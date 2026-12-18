"""C027 bounded public ABI witness for an already-built, admitted DLL.

No compiler, linker, process, module generation, or native call happens on import.
The CLI loads exactly one absolute DLL after source/oracle/content admission.
Its expected words come from the existing independent integer-dyadic witness;
this witness makes no caller-MXCSR, DAW, listening, or whole-ABI claim.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import struct
import sys


class WitnessError(RuntimeError):
    pass


PIN = "63963bbcaf10b6cf01e1df1909239981d4a192a1"
SOURCE = "examples/cooperation_effect.aud"
SOURCE_SHA = "a95c284968d50b55f907db2effdda24e6bdcc9e798a4e7465e4e6a54b5bb1e93"
REQUIREMENTS = [1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000]
EVENT_REQUIREMENTS = [1, 20, 12, 4, 4096]
HEADER = [0x41554401, 16, 0x473B8000, 0x00651064]
CANARY = 0xA5A5A5A5
SENTINEL = 0x7FC01234
INPUT_SIXTEENTHS = [-8, 4, 16, -16, 2, 0, -4, 8, 20, -12, 1, -1, 0, 2, 4, -8]
INPUT_WORDS = [0xBF000000, 0x3E800000, 0x3F800000, 0xBF800000,
               0x3E000000, 0, 0xBE800000, 0x3F000000,
               0x3FA00000, 0xBF400000, 0x3D800000, 0xBD800000,
               0, 0x3E000000, 0x3E800000, 0xBF000000]
OUTPUT_WORDS = [0xBE800000, 0xBE000000, 0x3F000000, 0,
                0xBE000000, 0, 0xBE800000, 0x3E800000,
                0x3FD00000, 0x3F880000, 0x3EC00000, 0x3E300000,
                0x3D900000, 0x3DC80000, 0x3E520000, 0x3E948000]
STATE_WORDS = [0xBE800000, 0, 0x3F000000, 0xBE800000,
               0, 0, 0xBE800000, 0x3EC00000,
               0x3FB80000, 0x3EB00000, 0x3E500000, 0x3D900000,
               0x3D100000, 0x3DA40000, 0x3E290000, 0x3E548000]
PARAMETER_WORDS = [0x3F000000] * 4 + [0x3F800000] * 5 + [0x3F000000] * 6 + [0xBE800000]
EVENTS = [(4, 0, 0x3E800000), (4, 0, 0x3F800000), (9, 0, 0x3F000000),
          (15, 0, 0x3E800000), (15, 0, 0xBE800000)]
ROUTES = [("disjoint", [16]), ("in-place", [0, 3, 0, 5, 0, 8, 0])]
EXPORTS = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"]
EVENT_EXPORTS = ["aud_query_events", "aud_process_events"]
SUPPORT = {
    "artifacts/development-C025/attempt-01/frontend/src/host.rs":
        "66c7d0106208e032ffbc9c42f25d911288dd16d7a8b61e423da1565e23994da1",
    "tests/public_modules.rs": "f6b4086150639b4b023f90b0038d5cc3943f20a729e98d7fd44272d1be71832e",
    "tests/public_events.rs": "5a15372703fa6fcbd47ff62b82ab2f75b5d9315a0ffca4cc0168a7567e29e5dc",
}


def words(values):
    return [f"{value:08x}" for value in values]


def dyadic_word(value, exponent):
    """Exact integer encoding; refuse any value requiring a rounding decision."""
    if value == 0:
        return 0
    sign = 0x80000000 if value < 0 else 0
    magnitude = abs(value)
    highest = magnitude.bit_length() - 1
    encoded = highest + exponent + 127
    if not 1 <= encoded <= 254:
        raise WitnessError("oracle dyadic exponent outside normal binary32")
    if highest <= 23:
        significand = magnitude << (23 - highest)
    else:
        shift = highest - 23
        if magnitude & ((1 << shift) - 1):
            raise WitnessError("oracle dyadic requires rounding")
        significand = magnitude >> shift
    return sign | (encoded << 23) | (significand & 0x7FFFFF)


def verify_integer_oracle():
    memory, gain = 0, 2
    input_words, output_words, state_words, parameter_words = [], [], [], []
    quarters = {0x3E800000: 1, 0x3F800000: 4, 0x3F000000: 2, 0xBE800000: -1}
    for frame, sixteenths in enumerate(INPUT_SIXTEENTHS):
        for offset, index, value in EVENTS:
            if offset == frame:
                if index != 0:
                    raise WitnessError("oracle parameter index differs")
                gain = quarters[value]
        driven = sixteenths * gain * (1 << 18)
        input_words.append(dyadic_word(sixteenths, -4))
        output_words.append(dyadic_word(driven + memory, -24))
        if memory % 2:
            raise WitnessError("oracle state division is not exact")
        memory = memory // 2 + driven
        state_words.append(dyadic_word(memory, -24))
        parameter_words.append(dyadic_word(gain, -2))
    if [input_words, output_words, state_words, parameter_words] != [INPUT_WORDS, OUTPUT_WORDS, STATE_WORDS, PARAMETER_WORDS]:
        raise WitnessError("literal oracle differs from independent integer dyadics")


def oracle_value():
    return {
        "schema": 1, "status": "C027_PUBLIC_ORACLE_PREDECLARED",
        "processor": "CooperationEffect", "language_revision": PIN,
        "source": {"path": SOURCE, "sha256": SOURCE_SHA}, "source_support": SUPPORT,
        "requirements": REQUIREMENTS, "event_requirements": EVENT_REQUIREMENTS,
        "initial_state_words": words(HEADER + [0x80000000, 0x3F000000]),
        "input_sixteenths": INPUT_SIXTEENTHS, "input_words": words(INPUT_WORDS),
        "output_words": words(OUTPUT_WORDS), "state_words": words(STATE_WORDS),
        "parameter_words": words(PARAMETER_WORDS),
        "events": [{"offset": offset, "index": index, "value_word": f"{value:08x}"} for offset, index, value in EVENTS],
        "routes": [{"name": name, "partition": partition} for name, partition in ROUTES],
        "frames_per_dll": 32, "dll_count": 12, "total_frames": 384,
        "export_calls_per_ordinary_dll": 33, "export_calls_per_event_dll": 18,
        "total_export_calls": 306,
        "derivation": "Integer units of 2^-24: driven=input_sixteenths*gain_quarters*2^18; output=driven+memory; memory=memory/2+driven. Ordered same-offset events select the last gain. Every encoding and division is exact.",
        "limits": ["Only these valid public operations and exact dyadic samples are qualified.",
                   "No caller MXCSR, DAW, listening, timing, or whole ABI qualification is claimed."],
    }


def _ordinary(path):
    path = Path(path)
    if not path.is_absolute() or path != path.resolve(strict=True):
        raise WitnessError("input path must be absolute and canonical")
    for candidate in [path] + list(path.parents):
        info = candidate.lstat()
        if stat.S_ISLNK(info.st_mode) or getattr(info, "st_file_attributes", 0) & 0x400:
            raise WitnessError("input namespace has a symbolic link or reparse point")
    if not stat.S_ISREG(path.stat().st_mode):
        raise WitnessError("input is not an ordinary file")
    return path


def _read_admitted(path, expected):
    if len(expected) != 64 or any(ch not in "0123456789abcdef" for ch in expected):
        raise WitnessError("expected SHA256 must be lowercase hexadecimal")
    path = _ordinary(path)
    data = path.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    if digest != expected:
        raise WitnessError(f"admitted bytes changed: {path}")
    return path, data


def witness(dll, expected_dll_sha256, event_extension, oracle, expected_oracle_sha256, report):
    """Perform one predeclared DLL load; report partial observations on failure."""
    if os.name != "nt":
        raise WitnessError("public witness requires Windows x64")
    import ctypes as c
    if c.sizeof(c.c_void_p) != 8 or sys.byteorder != "little":
        raise WitnessError("public witness requires little-endian 64-bit pointers")
    dll, _ = _read_admitted(dll, expected_dll_sha256)
    if dll.suffix.lower() != ".dll":
        raise WitnessError("public input must be a DLL")
    oracle, oracle_data = _read_admitted(oracle, expected_oracle_sha256)
    try:
        value = json.loads(oracle_data)
    except (UnicodeError, ValueError) as error:
        raise WitnessError("malformed public oracle") from error
    verify_integer_oracle()
    if value != oracle_value():
        raise WitnessError("public oracle differs from frozen declaration")
    report.update({"schema": 1, "status": "C027_PUBLIC_WITNESS_PENDING",
                   "dll": {"path": str(dll), "sha256": expected_dll_sha256},
                   "oracle": {"path": str(oracle), "sha256": expected_oracle_sha256},
                   "processor": "CooperationEffect", "event_extension": event_extension,
                   "routes": [], "call_log": [], "frames_processed": 0,
                   "load_library_succeeded": False, "free_library_status": None})
    u32, f32, i32 = c.c_uint32, c.c_float, c.c_int32
    state_pointer, float_pointer = c.POINTER(u32), c.POINTER(f32)

    class Requirements(c.Structure):
        _fields_ = [(name, u32) for name in ("abi_version", "struct_size", "state_bytes", "state_align",
                    "parameter_count", "input_count", "output_count", "max_frames", "latency_frames",
                    "scratch_bytes", "minimum_sample_rate", "maximum_sample_rate")]

    class EventRequirements(c.Structure):
        _fields_ = [(name, u32) for name in ("version", "struct_size", "event_size", "event_align", "capacity")]

    class Event(c.Structure):
        _fields_ = [("offset", u32), ("index", u32), ("value", f32)]

    if [(c.sizeof(t), c.alignment(t)) for t in (Requirements, EventRequirements, Event)] != [(48, 4), (20, 4), (12, 4)]:
        raise WitnessError("ctypes ABI extent/alignment differs")
    kernel = c.WinDLL("kernel32", use_last_error=True)
    kernel.LoadLibraryW.argtypes, kernel.LoadLibraryW.restype = [c.c_wchar_p], c.c_void_p
    kernel.GetProcAddress.argtypes, kernel.GetProcAddress.restype = [c.c_void_p, c.c_char_p], c.c_void_p
    kernel.FreeLibrary.argtypes, kernel.FreeLibrary.restype = [c.c_void_p], i32
    handle = kernel.LoadLibraryW(str(dll))
    if not handle:
        raise WitnessError(f"LoadLibraryW failed: {c.get_last_error()}")
    report["load_library_succeeded"] = True
    exports = {}
    prototypes = {
        "aud_query": c.CFUNCTYPE(i32, c.POINTER(Requirements), u32),
        "aud_prepare": c.CFUNCTYPE(i32, state_pointer, u32, f32, u32),
        "aud_reset": c.CFUNCTYPE(i32, state_pointer), "aud_release": c.CFUNCTYPE(i32, state_pointer),
        "aud_set_param": c.CFUNCTYPE(i32, state_pointer, u32, f32),
        "aud_process": c.CFUNCTYPE(i32, state_pointer, float_pointer, float_pointer, u32),
        "aud_query_events": c.CFUNCTYPE(i32, c.POINTER(EventRequirements), u32),
        "aud_process_events": c.CFUNCTYPE(i32, state_pointer, float_pointer, float_pointer, u32, c.POINTER(Event), u32),
    }
    state = (u32 * 8)(*[CANARY] * 8)

    def invoke(name, args, arguments, has_state=True):
        status = int(exports[name](*args))
        row = {"index": len(report["call_log"]), "export": name, "status": status,
               "arguments": arguments, "state_words": words(state[:6]) if has_state else None,
               "state_canaries": words(state[6:]) if has_state else None}
        report["call_log"].append(row)
        if status != 0:
            raise WitnessError(f"{name} returned {status}")
        if has_state and list(state[6:]) != [CANARY, CANARY]:
            raise WitnessError(f"{name} changed state canaries")
        return row

    def check_state(memory, gain, released=False):
        expected = ([0] + HEADER[1:] if released else HEADER) + [memory, gain]
        if list(state[:6]) != expected or list(state[6:]) != [CANARY, CANARY]:
            raise WitnessError("public state/header words differ")

    def at(buffer, offset):
        return c.cast(c.byref(buffer, offset * 4), float_pointer)

    try:
        admitted_exports = EXPORTS + (EVENT_EXPORTS if event_extension else [])
        for name in EXPORTS + EVENT_EXPORTS:
            address = kernel.GetProcAddress(handle, name.encode("ascii"))
            if bool(address) != (name in admitted_exports):
                raise WitnessError(f"public export presence differs: {name}")
            if address:
                exports[name] = prototypes[name](address)
        report["exported_names"] = admitted_exports
        query = (u32 * 14)(*[CANARY] * 14)
        invoke("aud_query", [c.cast(query, c.POINTER(Requirements)), 48], {"bytes": 48}, False)
        if list(query[:12]) != REQUIREMENTS or list(query[12:]) != [CANARY, CANARY]:
            raise WitnessError("public requirements/canaries differ")
        report["requirements"] = list(query[:12])
        report["event_requirements"] = None
        if event_extension:
            eq = (u32 * 7)(*[CANARY] * 7)
            invoke("aud_query_events", [c.cast(eq, c.POINTER(EventRequirements)), 20], {"bytes": 20}, False)
            if list(eq[:5]) != EVENT_REQUIREMENTS or list(eq[5:]) != [CANARY, CANARY]:
                raise WitnessError("public event requirements/canaries differ")
            report["event_requirements"] = list(eq[:5])
        for route_name, partition in ROUTES:
            in_place = route_name == "in-place"
            invoke("aud_prepare", [state, 24, f32(48000), 16], {"route": route_name, "bytes": 24, "sample_rate_word": "473b8000", "max_frames": 16})
            check_state(0x80000000, 0x3F000000)
            input_buffer = (u32 * 18)(*(INPUT_WORDS + [CANARY, CANARY]))
            output = input_buffer if in_place else (u32 * 18)(*([SENTINEL] * 16 + [CANARY, CANARY]))
            route = {"name": route_name, "partition": partition, "initial_state_words": words(state[:6]),
                     "callbacks": [], "output_words": None, "final_state_words": None, "lifecycle": []}
            report["routes"].append(route)
            start, gain = 0, 0x3F000000

            def process_segment(begin, end, event_rows):
                nonlocal gain
                frames = end - begin
                ip, op = (at(input_buffer, begin), at(output, begin)) if frames else (None, None)
                arguments = {"route": route_name, "start": begin, "frames": frames, "in_place": in_place}
                if event_extension:
                    arguments["events"] = [{"offset": offset - begin, "index": index, "value_word": f"{raw:08x}"} for offset, index, raw in event_rows]
                    raw_events = b"".join(struct.pack("<III", offset - begin, index, raw) for offset, index, raw in event_rows)
                    event_buffer = (Event * len(event_rows)).from_buffer_copy(raw_events) if event_rows else None
                    invoke("aud_process_events", [state, ip, op, frames, event_buffer, len(event_rows)], arguments)
                    if event_rows:
                        gain = event_rows[-1][2]
                else:
                    invoke("aud_process", [state, ip, op, frames], arguments)
                if frames:
                    if list(output[begin:end]) != OUTPUT_WORDS[begin:end]:
                        raise WitnessError("public output words differ at process segment")
                    check_state(STATE_WORDS[end - 1], gain)
                    report["frames_processed"] += frames
                else:
                    memory = 0x80000000 if begin == 0 else STATE_WORDS[begin - 1]
                    check_state(memory, gain)
                if list(output[16:]) != [CANARY, CANARY] or list(input_buffer[16:]) != [CANARY, CANARY]:
                    raise WitnessError("public audio-buffer canaries differ")
                if not in_place and list(input_buffer[:16]) != INPUT_WORDS:
                    raise WitnessError("public disjoint input changed")

            for frames in partition:
                end = start + frames
                local = [event for event in EVENTS if start <= event[0] < end]
                first_call = len(report["call_log"])
                if event_extension:
                    process_segment(start, end, local)
                else:
                    cursor = start
                    for offset, index, raw in local:
                        if offset > cursor:
                            process_segment(cursor, offset, [])
                        invoke("aud_set_param", [state, index, f32.from_buffer_copy(struct.pack("<I", raw))],
                               {"route": route_name, "offset": offset, "index": index, "value_word": f"{raw:08x}"})
                        gain = raw
                        memory = 0x80000000 if offset == 0 else STATE_WORDS[offset - 1]
                        check_state(memory, gain)
                        cursor = offset
                    process_segment(cursor, end, [])
                if frames and gain != PARAMETER_WORDS[end - 1]:
                    raise WitnessError("public parameter trace differs")
                route["callbacks"].append({"start": start, "frames": frames, "first_call": first_call,
                                           "last_call": len(report["call_log"]) - 1, "state_words": words(state[:6]),
                                           "output_prefix_words": words(output[:end])})
                start = end
            if start != 16 or list(output[:16]) != OUTPUT_WORDS:
                raise WitnessError("public route output extent differs")
            route["output_words"], route["final_state_words"] = words(output[:16]), words(state[:6])
            invoke("aud_reset", [state], {"route": route_name})
            check_state(0x80000000, 0xBE800000)
            route["lifecycle"].append({"operation": "reset", "state_words": words(state[:6])})
            invoke("aud_prepare", [state, 24, f32(48000), 16], {"route": route_name, "bytes": 24, "sample_rate_word": "473b8000", "max_frames": 16})
            check_state(0x80000000, 0x3F000000)
            route["lifecycle"].append({"operation": "reprepare", "state_words": words(state[:6])})
            invoke("aud_release", [state], {"route": route_name})
            check_state(0x80000000, 0x3F000000, True)
            route["lifecycle"].append({"operation": "release", "state_words": words(state[:6])})
        expected_calls = 18 if event_extension else 33
        if report["frames_processed"] != 32 or len(report["call_log"]) != expected_calls:
            raise WitnessError("public operation/frame population differs")
    finally:
        report["free_library_status"] = int(kernel.FreeLibrary(handle))
        if report["free_library_status"] != 1:
            raise WitnessError("FreeLibrary failed")
    _read_admitted(dll, expected_dll_sha256)
    _read_admitted(oracle, expected_oracle_sha256)
    report["dll_sha256_after"] = expected_dll_sha256
    report["oracle_sha256_after"] = expected_oracle_sha256
    report["export_calls"] = len(report["call_log"])
    report["status"] = "C027_PUBLIC_WITNESS_PASS"
    return report


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dll", required=True)
    parser.add_argument("--expected-dll-sha256", required=True)
    parser.add_argument("--events", choices=["ordinary", "events"], required=True)
    parser.add_argument("--oracle", required=True)
    parser.add_argument("--expected-oracle-sha256", required=True)
    options = parser.parse_args(argv)
    report = {"schema": 1, "status": "C027_PUBLIC_WITNESS_FAILED", "call_log": [], "routes": []}
    try:
        witness(options.dll, options.expected_dll_sha256, options.events == "events",
                options.oracle, options.expected_oracle_sha256, report)
    except Exception as error:
        report["status"] = "C027_PUBLIC_WITNESS_FAILED"
        report["failure"] = {"type": type(error).__name__, "message": str(error)}
        print(json.dumps(report, sort_keys=True, separators=(",", ":")))
        print(f"C027 public witness refused/failed: {error}", file=sys.stderr)
        return 1
    print(json.dumps(report, sort_keys=True, separators=(",", ":")))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
