"""Read-only C018 machine audit. No compiler or module execution."""
import json
import os
from pathlib import Path
import re
import subprocess

import audit_c015
from record_c018 import ROOT, OUT, digest, relative, write_new, control_bindings
from record_c017 import normalized_object


def main():
    destination = OUT/"root-machine-check.json"
    assert not destination.exists(), "Refusing to overwrite C018 decoding"
    record_path = OUT/"validation.json"; record = json.loads(record_path.read_text(encoding="utf-8"))
    assert control_bindings() == record["control_hashes"]
    declared = record["pointer_artifact_bindings"]
    paths = sorted([ROOT/n for key in ["candidate_objects","candidate_dlls"] for n in declared[key]])
    assert len(paths) == 26
    decoder = Path(os.environ.get("MUSICALQ_LLVM_BIN","C:/Program Files/LLVM/bin"))/"llvm-objdump.exe"
    assert digest(decoder) == record["tool_hashes"][str(decoder)]
    decode_root = OUT/"machine"; decode_root.mkdir()
    evidence = {relative(Path(__file__)):digest(Path(__file__)), "scripts/audit_c015.py":digest(ROOT/"scripts/audit_c015.py")}
    for name,value in evidence.items(): assert record["source_hashes"][name] == value
    entries = []; objects = []; decoded = []
    for index,path in enumerate(paths):
        assert digest(path) == record["artifact_hashes"][relative(path)]
        argv = [str(decoder),"-d","--x86-asm-syntax=intel",str(path)]
        result = subprocess.run(argv,capture_output=True)
        log = decode_root/f"{index:02}-{path.suffix[1:]}.txt"; log.write_bytes(result.stdout)
        stderr = log.with_suffix(".stderr.txt"); stderr.write_bytes(result.stderr)
        assert result.returncode == 0
        listing = result.stdout.decode("utf-8")
        assert not re.search(r"\bcallq?\b", listing), relative(path)
        binding = {"path":relative(log),"sha256":digest(log)}
        evidence.update({relative(log):digest(log),relative(stderr):digest(stderr),relative(path):digest(path)})
        decoded.append({"artifact":relative(path),"artifact_sha256":digest(path),"listing":binding["path"],"listing_sha256":binding["sha256"],"argv":argv})
        if path.suffix == ".dll":
            metadata = json.loads(path.with_suffix(".metadata.json").read_text(encoding="utf-8"))
            assert metadata["public_llvm_recompute_pointers"] is True
            names = ["aud_process","aud_process_events"] if metadata["event_extension"] else ["aud_process"]
            for name in names:
                item = audit_c015.audit(path,name,listing,binding)
                assert item["actual_stack_bytes"] < 4096 and item["actual_stack_bytes"] <= metadata["actual_maximum_stack_bytes"]
                assert item["imports_absent"] is True
                entries.append(item)
        else:
            normalized_object(path)  # Validate complete standard COFF, not only .text.
            objects.append({"path":relative(path),"sha256":digest(path),"helper_calls":False,
                "disassembly":binding,"linked":True,"helper_call_lines":[],"stack_probe_relocations":[],
                "stack_adjustment_lines":[line.strip() for line in listing.splitlines() if re.search(r"\b(sub|add)\s+rsp,",line)]})
    assert len(entries) == 20 and len(objects) == 13
    old = json.loads((ROOT/"docs/development/C016/evidence/validation.json").read_text(encoding="utf-8"))
    root = ROOT/record["test_artifact_root"]/"public-pointer-lifetimes"
    previous = ROOT/old["test_artifact_root"]/"public-literals"
    o3 = []
    for case in ["short","payload","poly"]:
        for suffix in ["ordinary","events"]:
            before = previous/case/f"interned-O3-{suffix}/public-llvm.dll"
            after = root/case/f"recompute-O3-{suffix}/public-llvm.dll"
            o3.append({"case":case,"events":suffix == "events","before":relative(before),"after":relative(after),
                "dll_equal":before.read_bytes() == after.read_bytes(),
                "normalized_coff_equal":normalized_object(before.with_suffix(".obj")) == normalized_object(after.with_suffix(".obj"))})
            evidence[relative(before)] = digest(before)
            evidence[relative(before.with_suffix(".obj"))] = digest(before.with_suffix(".obj"))
    write_new(destination,{"schema":1,"status":"C018_MACHINE_CHECK_PASS","validation_sha256":digest(record_path),
        "decoder":{"path":str(decoder),"sha256":digest(decoder)},"evidence_hashes":evidence,
        "decoded":decoded,"object_diagnostics":objects,"entries":entries,"processing_functions":20,"o3_comparisons":o3,
        "maximum_actual_processing_frame":max(item["actual_stack_bytes"] for item in entries)})
    print(json.dumps({"status":"C018_MACHINE_CHECK_PASS","dlls":13,"processing_functions":20,
        "maximum_frame":max(item["actual_stack_bytes"] for item in entries),"o3_equal":sum(item["dll_equal"] for item in o3)}))


if __name__ == "__main__": main()
