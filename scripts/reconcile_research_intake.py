import json
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if os.name == "nt":
    ROOT = Path("\\\\?\\" + str(ROOT))
PACK = ROOT / "docs/research/deepseek-compiler-2026-10-01"
REVIEW = ROOT / "docs/research/compiler-review-2026-10-01"


def main():
    inventory = json.loads((REVIEW / "inventory.json").read_text(encoding="utf-8"))
    intake = json.loads((PACK / "RESPONSE_INTAKE.json").read_text(encoding="utf-8"))
    previous = {record["prompt_id"]: record for record in intake["responses"]}
    responses = []
    witnesses = json.loads((REVIEW / "counterexamples.json").read_text(encoding="utf-8"))
    for topic in inventory["topics"]:
        topic_id = topic["id"]
        dossier = json.loads((REVIEW / "topics" / f"{topic_id}.json").read_text(encoding="utf-8"))
        record = dict(previous[topic_id])
        assert record["prompt_sha256"] == topic["prompt_sha256"]
        files = [f for f in inventory["files"] if f["topic"] == topic_id]
        latest = next((f for f in files if f["response_file"] == topic["latest_response"]), None)
        record.update({
            "status": {
                "MISSING": "MISSING_COMPLETED_BY_CODEX",
                "PARTIAL_SEQUENCE": "PARTIAL_COMPLETED_BY_CODEX",
                "FINAL_PRESENT": "RECEIVED_AND_REVIEWED",
            }[topic["intake_status"]],
            "review_status": "REVIEWED", "review_date": "2026-10-01",
            "completion_origin": dossier["completion_origin"],
            "raw_response_file": str(Path(latest["response_file"]).relative_to(PACK.relative_to(ROOT))).replace("\\", "/") if latest else None,
            "response_sha256": latest["response_sha256"] if latest else None,
            "model": latest["model"] if latest else None,
            "research_run_at": latest["timestamp"] if latest else None,
            "claim_review_file": f"../compiler-review-2026-10-01/topics/{topic_id}.md",
            "claim_review_json": f"../compiler-review-2026-10-01/topics/{topic_id}.json",
            "raw_attempts": [{k: f[k] for k in ["step", "total_steps", "status", "timestamp", "model", "response_file", "response_sha256", "metadata_file"]} for f in files],
            "material_rejections": [c["id"] for c in dossier["claims"] if c["verdict"] == "rejected"],
            "review_decisions": dossier["decisions"],
            "prototype_decision": "SEE_REVIEW_DOSSIER_AND_ROADMAP",
            "local_evidence": [f"../compiler-review-2026-10-01/counterexamples.json#{w['id']}" for w in witnesses["counterexamples"] if topic_id in w["topics"]],
        })
        if topic_id in {"C01", "C02", "C03", "C04", "C07", "C08", "C11", "C13", "C29"}:
            record["local_evidence"].append("../compiler-review-2026-10-01/compiler-evidence/validation.json")
        responses.append(record)
    intake["responses"] = responses
    intake["review_scope"] = "All saved attempts read; selected consequential claims verified or qualified using primary sources. Missing and partial topics completed locally. External benchmark/proof/listening claims are not reproduced unless a dossier records actual local evidence. Raw response documents are unchanged."
    (PACK / "RESPONSE_INTAKE.json").write_text(json.dumps(intake, indent=2) + "\n", encoding="utf-8")
    print(f"Reconciled {len(responses)} topic records without rewriting raw responses or prompts")


if __name__ == "__main__":
    main()
