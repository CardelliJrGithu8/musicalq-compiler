"""Independent finite C156 data transfer; no project imports, tools or image load.

Run only under the reviewed bounded plan. Fresh constructor/build provenance and
the host/fixture/reader remain separate review obligations. This compares a
current emission to immutable historical semantic/machine/image evidence; it
does not replay a decoder or grant canonical CompletionAdmission/runtime rights.
"""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import stat
import traceback
import zlib

ROOT = Path(__file__).resolve().parents[1]
OLD = ROOT / "artifacts/C145-f03-native-construction-01/outputs"
PIN = "a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8"
ROLES = {
    "source.aud": (634, "3a1c6ad74a80588810a73864745d1c2cd46901f5c60272af92c2ba1583c1ecb8"),
    "public-native-events.program.json": (5799, "2074360afee37975947f6ab6bd20eb1f199561ceb429b3eee6523e9398e6b194"),
    "public-native-events.plan.json": (3743, "5d078f686a706586ca0bfad66db3c65ae3713a770968141d9f01d067dc7fcfb6"),
    "public-native-events.identity.bin": (388, "3acb5f7f6e44384e48062a631725d04d4f4d2d6aa58600a4bad95b4c7667f1c3"),
    "public-native-events.descriptor.bin": (452, "02f66b1a986345bf7df0406c7b8b87c762001ccc91f5d35e10cc5a8a3e29e15d"),
    "public-native-events.layout.json": (343, "226b18f3aa1481c876afc96105efcdfc6abe42b4346a67b1b898b90e5a8663bc"),
    "public-native-events.bin": (4283, "8e86eccd776fb3bf52e47e9b28c42e05ccfe7c18b709273888e78636cc3f9e93"),
    "public-native-events.obj": (5016, "bb093a6e60d3029926f8baa07ca603552251186ebb57c49c344382e8a20c0ced"),
    "public-native-events.functions.json": (1027, "f7d2ee37a65c12cb6f1bc61add39b2904a16985143ecad9f85b9b1c7444e5dbc"),
}
HISTORY = {
    "artifacts/development-C146/STATIC_ADMISSION_01.json": "54c3040c38fa3cdbd7025ae5a341bbc5fe2af8f1274800ca40b9bfbf4b39862d",
    "artifacts/development-C146/STATIC_BASELINE_ROWS_02.json": "120627d667827d4547accda920f5b3f2d4084ba6e38d98e78d93a61ed2b0a328",
    "artifacts/development-C146/FINAL_CLOSE_REVIEW_01.md": "bb5c6e9080ab6f7bcdbe79ef1440f588569a8d57809c22adaa703b676f7c9850",
    "artifacts/development-C147/IMAGE_BASELINE_RAW_01.json": "663f03783205d399e3007a7637bffaf36cbe59f27655141e183ea299f0f2ff08",
    "artifacts/development-C147/STAGE_SEAL_01.json": "ac6b86e0773e7b10fe8e08aa5002b5378aa141ea6ebd70472dd583295a44eef7",
    "artifacts/development-C147/BASELINE_DATA_REVIEW_01.md": "172b6d06a631822e90f9c93e69aa6da55c080a2b667e212631eb54034143fd20",
    "artifacts/development-C147/CONTROL_DATA_REVIEW_01.md": "525e22e82552608649925c3d59a6293a3e25a8c400e2e0bf3e960dcf73987a9d",
    "artifacts/development-C147/FINAL_CLOSE_REVIEW_01.md": "da4b311aa7680df738ec98f32b9748dc8f16221d8eae894a46d1bea6eac57e82",
}
IMAGE = (6656, "ddd295b088da2f57897089cc1ccf06336f4cd776fd7c2b00496cfa3470d9009d")


def need(condition, message):
    if not condition:
        raise ValueError(message)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def pairs(items):
    out = dict(items)
    need(len(out) == len(items), "duplicate JSON key")
    return out


def decode(raw):
    def invalid(value):
        raise ValueError("nonfinite JSON: " + value)
    return json.loads(raw.decode("utf8"), object_pairs_hook=pairs, parse_constant=invalid)


def canonical(value):
    # JSON serialization preserves bool/int/float distinctions which == obscures.
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def read(path, cap, expected=None, bindings=None):
    path = Path(path)
    need(path.is_absolute(), "absolute input path required")
    for parent in path.parents:
        info = parent.lstat()
        need(stat.S_ISDIR(info.st_mode) and not stat.S_ISLNK(info.st_mode)
             and not getattr(info, "st_file_attributes", 0) & 0x400, "ordinary input ancestor")
    info = path.lstat()
    need(stat.S_ISREG(info.st_mode) and not stat.S_ISLNK(info.st_mode)
         and not getattr(info, "st_file_attributes", 0) & 0x400, "ordinary input file")
    need(0 <= info.st_size <= cap, "input byte cap")
    with path.open("rb") as handle:
        raw = handle.read(cap + 1)
    need(len(raw) == info.st_size and len(raw) <= cap, "complete bounded read")
    digest = sha(raw)
    if expected is not None:
        need(digest == expected, "historical input SHA mismatch: " + str(path))
    if bindings is not None:
        bindings.append({"path": str(path), "bytes": len(raw), "sha256": digest})
    return raw


def envelope(raw, expected_bytes, expected_sha):
    value = decode(raw)
    need(value["schema"] == "C130-complete-json-zlib-v1", "historical envelope schema")
    need(value["decoded_bytes"] == expected_bytes and value["decoded_sha256"] == expected_sha,
         "historical decoded identity")
    compressed = base64.b64decode(value["complete_json_zlib_base64"], validate=True)
    stream = zlib.decompressobj()
    output = stream.decompress(compressed, expected_bytes + 1)
    need(len(output) == expected_bytes and stream.eof and not stream.unused_data
         and not stream.unconsumed_tail and sha(output) == expected_sha, "complete historical JSON extent")
    return decode(output)


def compare_semantic(role, current, old):
    value, previous = decode(current), decode(old)
    if role.endswith("program.json"):
        need(value.pop("schema") == "C156-f03-typed-program-v1", "current Program schema")
        need(canonical(value.pop("inputs")) == "[]", "current Program inputs")
        need(canonical(value.pop("outputs")) == canonical([{"name": "y", "node": 17}]), "current Program output")
    else:
        need(value.pop("schema") == "C156-f03-typed-plan-v1", "current Plan schema")
        need(type(value.pop("ring_delay_count")) is int and decode(current)["ring_delay_count"] == 0,
             "current Plan ring delay count")
        need(value.pop("channels") is None, "current Plan channels")
    previous.pop("schema")
    need(canonical(value) == canonical(previous), "complete retained semantic fields differ: " + role)


def inspect(current_root, image_path):
    bindings, current = [], {}
    for role, (size, digest) in ROLES.items():
        old = read(OLD / role, 131072, digest, bindings)
        need(len(old) == size, "historical role extent")
        raw = read(current_root / role, 131072, bindings=bindings)
        current[role] = raw
        if role.endswith("program.json") or role.endswith("plan.json"):
            compare_semantic(role, raw, old)
        else:
            need(raw == old, "complete current role bytes differ: " + role)

    observation = decode(read(current_root / "SOURCE_PLAN_OBSERVATION.json", 131072, bindings=bindings))
    expected_observation = {
        "schema": "C156-f03-source-observation-v1", "language_revision": PIN,
        "source_program_plan_literal_graph": True, "exact_descriptor_baseline": True,
        "exact_identity_baseline": True, "certificate_verify": True,
        "query_words_source_model": [1,48,52,4,3,0,1,4096,0,0,8000,192000],
        "completion_info_words_source_model": [1,16,1,0,1,0],
        "event_query_words_source_model": [1,20,12,4,4096],
        "query_models_executed": False, "generated_dsp_executions": 0,
        "machine_admission": False, "image_admission": False, "runtime_admission": False,
    }
    need(canonical(observation) == canonical(expected_observation), "current source observation contract")
    historical = {name: read(ROOT / name, 262144, digest, bindings) for name, digest in HISTORY.items()}
    machine = decode(historical["artifacts/development-C146/STATIC_ADMISSION_01.json"])
    need(machine["accepted"] is True and machine["instruction_count"] == 690
         and machine["text_bytes"] == 4283 and machine["text_sha256"] == sha(current["public-native-events.bin"]),
         "closed historical machine admission")
    rows = envelope(historical["artifacts/development-C146/STATIC_BASELINE_ROWS_02.json"], 118269,
                    "6cc1bcda608e95ed51160175a479a963eedaecd95423fb8c66ee8bb332dbf17b")
    need(rows["schema"] == "C146-complete-decoded-baseline-rows-v1" and rows["instruction_count"] == 690
         and len(rows["rows"]) == 690, "complete admitted instruction observations")
    code = current["public-native-events.bin"]
    offset = 0
    for row in rows["rows"]:
        raw = bytes.fromhex(row["bytes"])
        need(type(row["offset"]) is int and type(row["size"]) is int and row["size"] > 0
             and row["offset"] == offset and len(raw) == row["size"]
             and code[offset:offset + len(raw)] == raw, "admitted instruction row byte join")
        offset += len(raw)
    need(offset == len(code), "complete current executable coverage")
    baseline = envelope(historical["artifacts/development-C147/IMAGE_BASELINE_RAW_01.json"], 11331,
                        "3097307a3b0d8761b0d816d5cf693b8ac4f1146034eb9a313e52572ecdfd7ce8")
    proof = baseline["returned"]
    need(baseline["accepted"] is True and baseline["exception"] is None and not baseline["audit_denials"]
         and proof["whole_executable_identity"] is True and proof["linked_image_admitted"] is True
         and proof["image_instruction_fixups"] == 0, "closed historical image admission")
    image = read(image_path, IMAGE[0], IMAGE[1], bindings)
    need(len(image) == IMAGE[0] and proof["inputs"]["image"] == {"bytes": IMAGE[0], "sha256": IMAGE[1]},
         "same retained admitted image")
    need(proof["inputs"]["text"] == {"bytes": len(code), "sha256": sha(code)}
         and proof["inputs"]["object"] == {"bytes": len(current["public-native-events.obj"]),
                                            "sha256": sha(current["public-native-events.obj"])}, "current image-input joins")
    need(current["public-native-events.obj"][140:140 + len(code)] == code
         and image[1024:1024 + len(code)] == code, "complete object and linked text byte identity")
    functions = decode(current["public-native-events.functions.json"])
    exports = {entry["name"]: entry for entry in proof["exports"]}
    need(len(exports) == len(proof["exports"]) == len(functions) == 10, "ten unique direct exports")
    for function in functions:
        entry = exports[function["name"]]
        need(entry["file_offset"] == 1024 + function["start"] and entry["rva"] == 4096 + function["start"],
             "retained export/function start join")
    runtime = proof["runtime_metadata"]
    need(runtime["entry_count"] == 2 and runtime["pdata_bytes"] == 24 and runtime["xdata_bytes"] == 16,
         "two retained unwind records")
    for entry in runtime["entries"]:
        function = next(item for item in functions if item["name"] == entry["name"])
        need((function["start"], function["end"], function["stack_bytes"]) ==
             (entry["object_begin"], entry["object_end"], entry["frame_bytes"]), "retained runtime/function join")
        for prefix in ("prolog", "epilog", "unwind"):
            raw = bytes.fromhex(entry[prefix + "_hex"])
            at = entry[prefix + "_file_offset"]
            need(image[at:at + len(raw)] == raw, "retained linked frame bytes")
    return {"status": "CURRENT_F03_SEMANTIC_AND_EMISSION_BYTES_MATCH_RETAINED_STATIC_AUTHORITY",
            "frontend_revision": PIN, "current_role_count": len(ROLES), "instruction_observations_transferred": 690,
            "code_bytes": len(code), "functions": len(functions), "image_sha256": sha(image),
            "historical_link_reused": True, "new_link_or_instruction_decoder_invocations": 0,
            "fresh_constructor_build_provenance_requires_independent_review": True,
            "canonical_completion_admission_issued": False, "host_admission": False,
            "runtime_admission": False, "generated_DSP_executions": 0, "bindings": bindings}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--current-root", type=Path, required=True)
    parser.add_argument("--image", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    need(args.current_root.is_absolute() and args.out.is_absolute(), "absolute constructor/output paths")
    need(not args.out.resolve().is_relative_to(args.current_root.resolve()), "output must be outside immutable constructor tuple")
    report = {"schema": "C156-independent-static-transfer/1", "accepted": False}
    exit_code = 1
    try:
        report.update(inspect(args.current_root, args.image))
        report["accepted"] = True
        exit_code = 0
    except Exception:
        report["error"] = traceback.format_exc()
    with args.out.open("x", encoding="utf8", newline="\n") as stream:
        stream.write(json.dumps(report, sort_keys=True, indent=2, allow_nan=False) + "\n")
        stream.flush()
    print(json.dumps({"accepted": report["accepted"], "report": str(args.out), "exit_code": exit_code}), flush=True)
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())
