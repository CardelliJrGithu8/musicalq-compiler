from hashlib import sha256
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ARCHIVES = [ROOT / f"docs/development/{decision}/evidence/historical-executables.json" for decision in ["C005", "C007", "C008", "C009", "C010", "C011", "C012", "C013"]]


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def drift(hashes):
    mismatches = []
    for relative, expected in hashes.items():
        path = ROOT / relative
        actual = digest(path) if path.is_file() else None
        if actual != expected:
            mismatches.append({"path": relative, "recorded_sha256": expected, "current_sha256": actual})
    return mismatches


def verify_archived_executables(mismatches):
    if not mismatches:
        return []
    archives = [json.loads(path.read_text(encoding="utf-8")) for path in ARCHIVES if path.is_file()]
    assert all(a["schema"] == 1 and a["status"] in [f"COPIED_AND_HASH_CHECKED_BEFORE_{decision}_BUILD" for decision in ["C005", "C007", "C008", "C009", "C010", "C011", "C012", "C013"]] for a in archives)
    verified = []
    for item in mismatches:
        entries = [a["files"][item["path"]] for a in archives if item["path"] in a["files"]
                   and a["files"][item["path"]]["sha256"] == item["recorded_sha256"]]
        assert entries, f"No preserved executable matches {item['path']} at {item['recorded_sha256']}"
        entry = entries[0]
        assert digest(ROOT / entry["archived_path"]) == entry["sha256"]
        verified.append(entry["archived_path"])
    return verified
