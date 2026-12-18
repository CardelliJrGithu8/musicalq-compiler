from collections import Counter
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path

from inventory_research import inventory
from validate_research_pack import validate

ROOT = Path(__file__).resolve().parents[1]
if os.name == "nt":
    ROOT = Path("\\\\?\\" + str(ROOT))
REVIEW = ROOT / "docs/research/compiler-review-2026-10-01"
PACK = ROOT / "docs/research/deepseek-compiler-2026-10-01"


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def validate_review(require_current_evidence=True):
    original = json.loads((REVIEW / "inventory.json").read_text(encoding="utf-8"))
    current = inventory()
    assert current == original, "Raw response inventory changed since review started"
    assert not current["orphan_response_files"]
    assert not current["summary"]["prompt_hash_mismatches"]
    assert current["summary"]["wrapped_response_length_matches"] == 64
    expected_files = {r["response_file"]: r["response_sha256"] for r in current["files"]}
    expected_prompts = {t["prompt_file"]: t["prompt_sha256"] for t in current["topics"]}
    covered = {}
    covered_prompts = set()
    claims = []
    origins = Counter()
    dossiers = []
    for topic in current["topics"]:
        topic_id = topic["id"]
        path = REVIEW / "topics" / f"{topic_id}.json"
        record = json.loads(path.read_text(encoding="utf-8"))
        markdown = path.with_suffix(".md")
        assert markdown.is_file() and len(markdown.read_text(encoding="utf-8")) > 300
        assert record["topic_id"] == topic_id
        assert record["questions_answered"] == [1, 2, 3, 4, 5, 6]
        wanted_origin = {
            "MISSING": "completed_by_codex",
            "PARTIAL_SEQUENCE": "completed_partial_deepseek",
            "FINAL_PRESENT": "reviewed_deepseek",
        }[topic["intake_status"]]
        assert record["completion_origin"] == wanted_origin
        origins[wanted_origin] += 1
        for entry in record["read_files"]:
            relative = entry["path"]
            if relative in expected_prompts:
                assert relative == topic["prompt_file"]
                assert relative not in covered_prompts
                assert entry["read_complete"] is True
                assert entry["sha256"] == expected_prompts[relative] == digest(ROOT / relative)
                covered_prompts.add(relative)
                continue
            assert relative in expected_files, relative
            assert relative not in covered, relative
            assert entry["read_complete"] is True
            assert entry["sha256"] == expected_files[relative] == digest(ROOT / relative)
            covered[relative] = topic_id
        assert {p for p, t in covered.items() if t == topic_id} == {
            r["response_file"] for r in current["files"] if r["topic"] == topic_id
        }
        assert record["claims"] and record["decisions"]
        assert "source_access_limits" in record
        for claim in record["claims"]:
            assert claim["id"].startswith(topic_id)
            assert claim["verdict"] in {"confirmed", "qualified", "rejected", "unverified"}
            for field in ["claim", "evidence_status", "scope", "action"]:
                assert claim[field]
            assert isinstance(claim["source_urls"], list)
            assert all(url.startswith("https://") for url in claim["source_urls"])
            claims.append({"topic_id": topic_id, **claim})
        dossiers.append({
            "topic_id": topic_id,
            "completion_origin": wanted_origin,
            "json_sha256": digest(path),
            "markdown_sha256": digest(markdown),
        })
    assert set(covered) == set(expected_files)
    assert len({c["id"] for c in claims}) == len(claims)
    intake = json.loads((PACK / "RESPONSE_INTAKE.json").read_text(encoding="utf-8"))
    for topic, record in zip(current["topics"], intake["responses"]):
        assert topic["id"] == record["prompt_id"]
        assert record["review_status"] == "REVIEWED"
        assert record["claim_review_file"] == f"../compiler-review-2026-10-01/topics/{topic['id']}.md"
        assert record["completion_origin"] == next(d["completion_origin"] for d in dossiers if d["topic_id"] == topic["id"])
    compiler = json.loads((REVIEW / "compiler-evidence/validation.json").read_text(encoding="utf-8"))
    assert compiler["exit_code"] == 0 and compiler["expected_result_seen"] is True
    assert compiler["expected_integration_tests"] == 8
    assert digest(REVIEW / "compiler-evidence/cargo-test.log") == compiler["log_sha256"]
    compiler_mismatches = [relative for relative, expected in {**compiler["source_hashes"], **compiler["artifact_hashes"]}.items()
                           if not (ROOT / relative).is_file() or digest(ROOT / relative) != expected]
    cli = json.loads((REVIEW / "compiler-evidence/cli-validation.json").read_text(encoding="utf-8"))
    assert cli["status"] == "PASS" and cli["frames"] == 480
    assert cli["native_llvm_wav_byte_equality"] is True
    assert digest(REVIEW / "compiler-evidence/cli.log") == cli["log_sha256"]
    cli_expected = {"target/release/audioc.exe": cli["executable_sha256"], "examples/decay.aud": cli["source_sha256"], **cli["wav_hashes"]}
    cli_mismatches = [relative for relative, expected in cli_expected.items()
                      if not (ROOT / relative).is_file() or digest(ROOT / relative) != expected]
    if require_current_evidence:
        assert not compiler_mismatches and not cli_mismatches, (
            "C002 evidence describes an earlier compiler snapshot; use explicit --historical to validate research/log integrity "
            "and report current byte mismatches without claiming a current execution pass", compiler_mismatches, cli_mismatches)
    assert (REVIEW / "A_IMPLEMENTATION_REVIEW.md").is_file()
    (REVIEW / "claim-ledger.json").write_text(json.dumps({
        "schema": 1, "date": "2026-10-01", "claims": claims,
        "scope": "Selected consequential claims and recommendations, not a warranty for every sentence of raw output. Verified citations are scoped; source reading does not reproduce external measurements.",
    }, indent=2) + "\n", encoding="utf-8")
    result = {
        "status": "PASS", "date": "2026-10-01",
        "topics": len(dossiers), "questions_addressed": len(dossiers) * 6,
        "raw_responses_accounted_for": len(covered),
        "explicit_prompt_read_records": len(covered_prompts),
        "raw_responses_unchanged": True, "completion_origins": dict(origins),
        "claim_count": len(claims), "verdicts": dict(Counter(c["verdict"] for c in claims)),
        "execution_evidence_mode": "current_required" if require_current_evidence else "historical_snapshot",
        "compiler_test_evidence_hashes_current": not compiler_mismatches,
        "compiler_snapshot_byte_mismatches": compiler_mismatches,
        "compiler_integration_tests_passed": compiler["expected_integration_tests"],
        "release_cli_render_evidence_hashes_current": not cli_mismatches,
        "cli_snapshot_byte_mismatches": cli_mismatches,
        "dossiers": dossiers, "prompt_pack": validate(),
        "scope": "Research coverage, original research byte integrity and retained execution-log integrity. Historical mode does not assert current compiler/artifact equality or rerun historical tests. C002 execution remains a snapshot; current development evidence is separate. Independent reviewers assessed consequential claims using cited primary sources. Hypotheses and host gaps remain explicit.",
    }
    (REVIEW / "validation.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    return {k: v for k, v in result.items() if k not in {"dossiers", "prompt_pack"}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--historical", action="store_true", help="Validate retained C002 research/logs and explicitly report drift from its source/artifact snapshot")
    arguments = parser.parse_args()
    result = validate_review(require_current_evidence=not arguments.historical)
    print(json.dumps({k: v for k, v in result.items() if not k.endswith("byte_mismatches")}, indent=2))
