"""C013 retained-data reader: canonicalize only the root audit's DLL path keys.

The frozen producer, validator and execution record remain byte-exact. The
original validator still performs every numerical/count/byte/source check.
"""
from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

import validate_c013 as frozen

ROOT = frozen.ROOT
REPAIR = ROOT / "docs/development/C013/evidence/postcheck/repair.json"


def main():
    repair = json.loads(REPAIR.read_text(encoding="utf-8"))
    assert repair["schema"] == 1 and repair["status"] == "READ_ONLY_PATH_BINDING_REPAIR_DECLARED"
    for name, expected in repair["bindings"].items():
        assert sha256((ROOT / name).read_bytes()).hexdigest() == expected, name
    review = (ROOT / "docs/development/C013/INDEPENDENT_REVIEW.md").read_text(encoding="utf-8")
    assert "C013_READ_ONLY_PATH_ADAPTER_ACCEPTED_BEFORE_USE" in review
    original = frozen.verify_root_pe_binding

    def canonical_root_pe_binding(record, require=False):
        canonical = deepcopy(record)
        for image in canonical["compiler_compact_artifact_bindings"]["compiler_builds"]:
            dll = image["pe"]["dll"]
            path = (ROOT / dll["path"]).resolve().relative_to(ROOT).as_posix()
            assert record["artifact_hashes"][path] == dll["sha256"]
            dll["path"] = path
        return original(canonical, require=require)

    frozen.verify_root_pe_binding = canonical_root_pe_binding
    if "--check-git-head" in sys.argv:
        names = [Path(__file__).resolve().relative_to(ROOT).as_posix()]
        for name in names:
            assert subprocess.check_output(["git", "show", f"HEAD:{name}"], cwd=ROOT) == (ROOT / name).read_bytes(), name
    frozen.main()


if __name__ == "__main__":
    main()
