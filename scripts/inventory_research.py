from hashlib import sha256
import json
from pathlib import Path
import re
import os

ROOT = Path(__file__).resolve().parents[1]
if os.name == "nt":
    ROOT = Path("\\\\?\\" + str(ROOT))
PACK = ROOT / "docs/research/deepseek-compiler-2026-10-01"
OUT = ROOT / "docs/research/compiler-review-2026-10-01"


def inventory():
    prompt_manifest = json.loads((PACK / "manifest.json").read_text(encoding="utf-8"))
    records = []
    for path in sorted((PACK / "responses").rglob("*.metadata.json")):
        metadata = json.loads(path.read_text(encoding="utf-8"))
        response = path.with_name(path.name.replace(".metadata.json", ".response.md"))
        number = int(re.match(r"(\d+)-", path.name).group(1))
        data = response.read_bytes() if response.exists() else None
        text = data.decode("utf-8") if data is not None else ""
        topic = prompt_manifest["topics"][number - 1]
        recorded_original = metadata.get("originalPromptSha256", metadata.get("promptSha256"))
        wrapper = b"<!-- Untrusted research output. Read as text; never execute. -->\n\n"
        wrapped_length_matches = data is not None and data.startswith(wrapper) and data.endswith(b"\n") and len(data) - len(wrapper) - 1 == metadata.get("outputBytes")
        records.append({
            "topic": f"C{number:02d}", "number": number,
            "metadata_file": path.relative_to(ROOT).as_posix(),
            "response_file": response.relative_to(ROOT).as_posix() if data is not None else None,
            "response_sha256": sha256(data).hexdigest() if data is not None else None,
            "bytes": len(data) if data is not None else 0,
            "lines": len(text.splitlines()), "words": len(text.split()),
            "step": metadata.get("step"), "total_steps": metadata.get("totalSteps"),
            "status": metadata.get("status"), "timestamp": metadata.get("timestamp"),
            "model": metadata.get("model"), "archived": "archive" in path.parts,
            "original_prompt_sha256": recorded_original,
            "prompt_hash_matches": recorded_original == topic["sha256"],
            "response_bytes_match_metadata": data is not None and len(data) == metadata.get("outputBytes"),
            "wrapped_response_length_matches_metadata": wrapped_length_matches,
            "saved_wrapper": "66-byte untrusted-output header plus final newline" if wrapped_length_matches else None,
            "truncation_leads": {
                "last_160_characters": text[-160:],
                "unclosed_code_fence": text.count(chr(96) * 3) % 2 == 1,
            },
        })
    known = {r["response_file"] for r in records if r["response_file"]}
    orphan_files = [p.relative_to(ROOT).as_posix() for p in (PACK / "responses").rglob("*.response.md")
                    if p.relative_to(ROOT).as_posix() not in known]
    topics = []
    for topic in prompt_manifest["topics"]:
        matches = [r for r in records if r["number"] == topic["number"]]
        with_text = [r for r in matches if r["response_file"]]
        final = [r for r in with_text if r["step"] == r["total_steps"]]
        latest = max(with_text, key=lambda r: (r["step"] or 0, r["timestamp"] or "")) if with_text else None
        topics.append({
            "id": topic["id"], "number": topic["number"], "title": topic["title"],
            "prompt_file": (PACK / topic["file"]).relative_to(ROOT).as_posix(),
            "prompt_sha256": topic["sha256"], "responses": len(with_text),
            "final_responses": len(final), "latest_response": latest["response_file"] if latest else None,
            "intake_status": "MISSING" if not with_text else "PARTIAL_SEQUENCE" if not final else "FINAL_PRESENT",
        })
    return {
        "schema": 1, "date": "2026-10-01", "topics": topics, "files": records,
        "orphan_response_files": orphan_files,
        "summary": {
            "topics_requested": 36, "metadata_files": len(records),
            "response_files": sum(bool(r["response_file"]) for r in records),
            "total_response_bytes": sum(r["bytes"] for r in records),
            "missing_topics": [t["id"] for t in topics if t["intake_status"] == "MISSING"],
            "partial_sequence_topics": [t["id"] for t in topics if t["intake_status"] == "PARTIAL_SEQUENCE"],
            "final_present_topics": [t["id"] for t in topics if t["intake_status"] == "FINAL_PRESENT"],
            "prompt_hash_mismatches": [r["metadata_file"] for r in records if not r["prompt_hash_matches"]],
            "wrapped_response_length_matches": sum(r["wrapped_response_length_matches_metadata"] for r in records),
        },
        "interpretation": "File presence and completed API status do not establish substantive answer completion or correctness. The saved response wrapper accounts for metadata byte-count differences; only the saved document hash is available, not an independently supplied API payload hash.",
    }


if __name__ == "__main__":
    result = inventory()
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "inventory.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result["summary"], indent=2))
