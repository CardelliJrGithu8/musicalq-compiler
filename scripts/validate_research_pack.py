from collections import Counter
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import zipfile

ROOT = Path(__file__).resolve().parents[1]
if os.name == "nt":
    ROOT = Path("\\\\?\\" + str(ROOT))
PACK = ROOT / "docs" / "research" / "deepseek-compiler-2026-10-01"
ARCHIVE = ROOT / "artifacts" / "deepseek-compiler-36-prompts-2026-10-01.zip"


def validate(check_archive=True):
    manifest = json.loads((PACK / "manifest.json").read_text(encoding="utf-8"))
    hashes = json.loads((PACK / "_prompt-sha256.json").read_text(encoding="utf-8"))
    topics = manifest["topics"]
    files = sorted((PACK / "prompts").glob("*.md"))
    assert len(files) == len(topics) == len(hashes) == 36
    assert [t["number"] for t in topics] == list(range(1, 37))
    assert len({t["id"] for t in topics}) == 36
    assert set(p.relative_to(PACK).as_posix() for p in files) == set(t["file"] for t in topics)
    shared = (PACK / "SHARED_CONTEXT.md").read_text(encoding="utf-8")
    assert sha256(shared.encode("utf-8")).hexdigest() == manifest["shared_context_sha256"]
    texts = []
    questions = 0
    unique_questions = set()
    privacy_patterns = [
        r"(?i)(?<![a-z0-9])[a-z]:[\\/]", r"(?i)C:/Users", r"(?i)\bprofe\b",
        r"(?i)EARTHQUAKE|KEEL|MusicalQ|AudioLang|Claude Projects|Codex Projects",
        r"(?i)ef52a4c|0162ae9", r"(?i)104\s*%", r"sk-[A-Za-z0-9]{12,}",
        r"(?i)api[_ -]?key\s*[:=]\s*\S+",
    ]
    for topic in topics:
        data = (PACK / topic["file"]).read_bytes()
        assert not data.startswith(b"\xef\xbb\xbf")
        assert b"\r" not in data and data.endswith(b"\n") and not data.endswith(b"\n\n")
        text = data.decode("utf-8")
        assert text.count(shared.rstrip()) == 1
        assert text.startswith(f"# {topic['number']:02d} {topic['title']}\n")
        assert f"Prompt ID: {topic['id']}" in text
        focused = text.split("## Six focused research questions\n\n", 1)[1].split("\n\n## Required synthetic experiment", 1)[0]
        numbered = re.findall(r"^([1-6])\. (.+)$", focused, flags=re.MULTILINE)
        assert [int(i) for i, _ in numbered] == list(range(1, 7))
        assert [q for _, q in numbered] == topic["questions"]
        questions += len(numbered)
        unique_questions.update(q for _, q in numbered)
        assert len(text.split()) == topic["words"] and len(data) == topic["bytes"]
        digest = sha256(data).hexdigest()
        assert digest == topic["sha256"] == hashes[topic["id"]]["sha256"]
        assert hashes[topic["id"]]["file"] == topic["file"]
        assert 600 <= topic["words"] <= 1800
        for pattern in privacy_patterns:
            assert re.search(pattern, text) is None, (topic["id"], pattern)
        for section in ["## Decision to resolve", "## Specific rejection condition",
                        "## Research method and response", "## Primary source starting points"]:
            assert text.count(section) == 1
        texts.append(text)
    assert questions == manifest["question_count"] == len(unique_questions) == 216
    groups = Counter(t["group"] for t in topics)
    assert len(groups) == 6 and all(n == 6 for n in groups.values())
    book = (PACK / "ALL_36_PROMPTS.md").read_text(encoding="utf-8")
    assert len(re.findall(r"^# \d{2} ", book, flags=re.MULTILINE)) == 36
    first_prompt = book.index("# 01 ")
    assert book[first_prompt:] == "\n".join(texts)
    intake = json.loads((PACK / "RESPONSE_INTAKE.json").read_text(encoding="utf-8"))
    assert len(intake["responses"]) == 36
    assert [r["prompt_id"] for r in intake["responses"]] == [t["id"] for t in topics]
    for record, topic in zip(intake["responses"], topics):
        assert record["prompt_sha256"] == topic["sha256"]
    immutable_names = {t["file"] for t in topics} | {
        "manifest.json", "_prompt-sha256.json", "SHARED_CONTEXT.md", "ALL_36_PROMPTS.md"
    }
    for name in immutable_names:
        data = (PACK / name).read_bytes()
        assert not data.startswith(b"\xef\xbb\xbf") and b"\r" not in data
        data.decode("utf-8")
    archive_entries = None
    if check_archive:
        expected = {name: (PACK / name).read_bytes() for name in immutable_names}
        with zipfile.ZipFile(ARCHIVE) as archive:
            assert archive.testzip() is None
            assert len(archive.namelist()) == len(set(archive.namelist()))
            assert set(expected).issubset(archive.namelist())
            for name, data in expected.items():
                assert archive.read(name) == data, name
            archive_entries = len(archive.namelist())
    return {
        "status": "PASS",
        "prompt_count": 36,
        "focused_questions": questions,
        "unique_questions": len(unique_questions),
        "groups": dict(groups),
        "numbering": "PASS",
        "embedded_context_equality": "PASS",
        "combined_book_exact_equality": "PASS",
        "prompt_sha256": "PASS",
        "utf8_no_bom_lf": "PASS",
        "privacy_pattern_scan": "PASS",
        "response_intake_identity": "PASS",
        "archive_byte_equality": "PASS_IMMUTABLE_PROMPT_MEMBERS" if check_archive else "PENDING",
        "archive_entries": archive_entries,
        "archive_members_compared": len(immutable_names) if check_archive else 0,
        "scope": "Immutable prompts and original ZIP members only. Intake and review documents may evolve; returned research bytes are preserved and checked by validate_research_review.py. No factual correctness or performance is established by this validator.",
    }


if __name__ == "__main__":
    print(json.dumps(validate(), indent=2))
