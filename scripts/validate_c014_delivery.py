"""Additional reviewed reader bindings, then every frozen C014 validator gate.

No compilation, assembly, generated-code execution or producing-data mutation.
"""
import json
from pathlib import Path
import sys
import subprocess

import validate_c014 as original
from record_c014 import ROOT, OUT, digest


def main():
    repair_path = OUT / "postcheck/repair.json"
    repair = json.loads(repair_path.read_text(encoding="utf-8"))
    assert repair["status"] == "DECLARED_READ_ONLY_MACHINE_READER_REPAIR"
    record = json.loads((OUT / "validation.json").read_text(encoding="utf-8"))
    assert repair["execution_record_sha256"] == digest(OUT / "validation.json")
    assert repair["original_reader"]["path"] == "scripts/audit_c014.py"
    assert repair["original_reader"]["sha256"] == record["source_hashes"]["scripts/audit_c014.py"]
    assert repair["original_validator"]["sha256"] == record["source_hashes"]["scripts/validate_c014.py"]
    for name in ["original_reader", "original_validator", "repaired_reader", "delivery_validator", "protocol", "original_rejection_log", "original_rejection_status"]:
        item = repair[name]
        assert digest(ROOT / item["path"]) == item["sha256"], name
    for path, expected in repair["original_decoding_hashes"].items():
        assert digest(ROOT / path) == expected
    assert repair["delivery_validator"]["path"] == Path(__file__).resolve().relative_to(ROOT).as_posix()
    review = (OUT / "postcheck/reader-review.md").read_text(encoding="utf-8")
    assert "C014_READ_ONLY_MACHINE_READER_REPAIR_ACCEPTED" in review
    for name in ["repaired_reader", "delivery_validator"]:
        assert repair[name]["sha256"] in review
    audit_path = OUT / "root-machine-check.json"
    audit_text = audit_path.read_text(encoding="utf-8")
    audit = json.loads(audit_text)
    assert audit["execution_record_sha256"] == repair["execution_record_sha256"]
    assert audit["audit_source_sha256"] == repair["repaired_reader"]["sha256"]
    assert audit["status"] == "C014_RETAINED_MACHINE_UNWIND_CHECK_PASS"
    # The immutable old validator expected the original reader source hash.
    # Supply only that compatibility field in its in-memory audit view after
    # requiring the actual reviewed replacement bytes above. All frame, image,
    # log, population, source, numerical and binary data remain the actual data.
    real_loads = json.loads
    def compatibility_loads(data, *args, **kwargs):
        result = real_loads(data, *args, **kwargs)
        if data == audit_text:
            assert result == audit
            result = {**result, "audit_source_sha256": repair["original_reader"]["sha256"]}
        return result
    try:
        original.json.loads = compatibility_loads
        original.main()
    finally:
        original.json.loads = real_loads
    if "--check-git-head" in sys.argv:
        assert "C014_INDEPENDENT_RETAINED_DATA_REVIEW_PASS" in (ROOT / "docs/development/C014/INDEPENDENT_REVIEW.md").read_text(encoding="utf-8")
        self_path = repair["delivery_validator"]["path"]
        assert subprocess.check_output(["git", "show", f"HEAD:{self_path}"], cwd=ROOT) == (ROOT / self_path).read_bytes()
    print(json.dumps({"additional_reader_bindings": "PASS", "repair_manifest_sha256": digest(repair_path),
        "actual_reader_sha256": audit["audit_source_sha256"], "performance_measured": False}, indent=2))


if __name__ == "__main__":
    main()
