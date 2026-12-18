from hashlib import sha256
import json
from pathlib import Path
import zipfile

from research_topics import TOPICS

ROOT = Path(__file__).resolve().parents[1]
PACK = ROOT / "docs" / "research" / "deepseek-compiler-2026-10-01"
ARCHIVE = ROOT / "artifacts" / "deepseek-compiler-36-prompts-2026-10-01.zip"

SOURCES = {
    "langref": ("LLVM 22 language reference",
                "https://releases.llvm.org/22.1.0/docs/LangRef.html"),
    "codegen": ("LLVM target independent code generator",
                "https://llvm.org/docs/CodeGenerator.html"),
    "vectorizers": ("LLVM vectorization documentation",
                    "https://llvm.org/docs/Vectorizers.html"),
    "benchmark": ("LLVM benchmarking guidance",
                  "https://llvm.org/docs/Benchmarking.html"),
    "alive2": ("Alive2 project and verification documentation",
               "https://github.com/AliveToolkit/alive2"),
    "faust": ("Faust compiler optimization documentation",
              "https://faustdoc.grame.fr/manual/optimizing/"),
    "x64": ("Microsoft x64 calling convention",
            "https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170"),
    "coff": ("Microsoft PE and COFF format",
             "https://learn.microsoft.com/en-us/windows/win32/debug/pe-format"),
    "orc": ("LLVM ORC design and implementation",
            "https://llvm.org/docs/ORCv2.html"),
    "portaudio": ("PortAudio callback guidance",
                  "https://portaudio.com/docs/v19-doxydocs/writing_a_callback.html"),
    "egg": ("egg project and equality saturation research",
            "https://egraphs-good.github.io/"),
    "remarks": ("LLVM optimization remarks",
                "https://llvm.org/docs/Remarks.html"),
    "mca": ("LLVM machine code analysis tool",
            "https://llvm.org/docs/CommandGuide/llvm-mca.html"),
}

SHARED = """## Shared context

Research a proposed native audio programming language and compiler whose implementation language is Rust. The source must support new user-written arithmetic, pure functions, recurrences and stateful processors; a catalog of prewritten sounds is insufficient. The intended pipeline is source to a verified typed audio representation, explicit execution planning, a shared lowered representation, and native objects/modules. Generating C, C++ or Rust source as the compiler's intermediate implementation is outside this research direction.

Investigate both a competent LLVM backend and a genuinely original, initially narrow custom-native backend. The first target is Windows x64 with a baseline SSE2 path; optional features need explicit CPU/OS requirements. Assemblers, reviewed encoders, object writers and linkers may be reused if declared. Original code-generation decisions and original byte encoding are separate provenance claims. Neither backend is required to win. No existing functionality, speedup, proprietary benchmark or production hosting is asserted by this brief.

Optimize useful audio computation per budget while preserving declared observable behavior: output samples, timestamped events, prior-state reads and tick-boundary state commits, channel/voice identity, latency and future state evolution. Default strict semantics must specify floating-point rounding, contraction, reordering, denormals and exceptional values on a pinned target. Approximation, slower control updates, precision changes, tail truncation and algorithm replacement need separate explicit permission and quality contracts.

Compilation, optimizer search, network requests, dynamic loading, allocation and retirement stay outside audio callbacks. Preparation preallocates processing memory; work and queues are bounded. A finite test run is not a hard real-time guarantee. Research execution deadlines and interference separately from offline throughput.

Use synthetic public examples only. Assume no access to a private repository, product topology, user patches, unpublished measurements or prior answers. Make this response self-contained. Use a stateless kernel, a user-defined recurrence and independent polyphonic voices where relevant, including odd/zero frames, sparse activity, automation, resets and long feedback.

Compare both fixed-plan backend behavior and end-to-end compiler behavior when applicable. Give LLVM normal lawful optimizations and vectorization, and give any C++ or other compiled baseline equal semantics, features and specialization knowledge. No guaranteed speed factor or universal superiority is assumed.
"""

DELIVERABLE = """## Research method and response

Conduct deep research and provide checkable derivations, explicit assumptions and executable ideas. Answer all six questions specifically; do not return a generic survey or imply access to implementation files. Prioritize the named decision and smallest decisive experiment.

Use these sections:

1. **Recommended decision.** State the best current engineering choice, why, and what evidence could change it.
2. **Primary evidence and prior art.** Aim for 4 to 8 relevant official manuals, original papers or author-maintained implementations. Cite direct URLs, applicable versions, sections and the exact claim supported. The starting links below are leads, not verified support for a proposed result. Verify important passages and mark inaccessible or unverified references; never invent citations.
3. **Answers to the six questions.** Include concrete synthetic examples, equations or compact IR/pseudocode where useful. Explain numerical, state, event, alias, ABI and resource assumptions as relevant.
4. **Candidate mechanisms.** Compare a strong established approach with a technically different candidate where justified. Give preconditions, preserved observations, expected cost mechanism, fallback and counterexample for each. Classify ideas as established, adaptation, proposed contribution, reproduced contribution or rejected. Do not claim novelty or patent clearance from unfamiliarity.
5. **Smallest decisive experiment.** Specify useful outputs, oracle, development and held-out cases, negative tests, pass ablations, equal baseline allowances, target/toolchain, setup versus timed work, raw-result fields, uncertainty and a fixed time/memory/search budget. Predeclare practical acceptance and disconfirmation criteria. When runtime or hardware is unavailable, provide a reproducible protocol and label predicted results HYPOTHESIS; do not fabricate execution.
6. **Claim ledger and next task.** Give stable claim IDs using this prompt's ID followed by a suffix, claim, primary evidence, applicability limits, confidence and the local falsification test. Use VERIFIED only for clearly identified evidence actually checked or executed, REPORTED_NOT_REPRODUCED for unrerun external results, HYPOTHESIS for proposed mechanisms and UNKNOWN for gaps. Separate source verification from local target validation. End with one bounded prototype task, expected artifacts, stop rule and independent reviewer questions.

Preserve negative results and contradictions. Distinguish mathematical proof, restricted machine checking, sampled correctness, empirical performance and listening evidence. A lower operation count is a cost model, not a measured speedup; a sampled error maximum is not a certified bound; matching outputs in two backends does not exclude a shared mistake.
"""


def normalize(text):
    return text.replace("\r\n", "\n").rstrip() + "\n"


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(normalize(text).encode("utf-8"))


def hash_bytes(data):
    return sha256(data).hexdigest()


def prompt(topic):
    questions = "\n".join(f"{i}. {q}" for i, q in enumerate(topic["questions"], 1))
    sources = "\n".join(f"- [{SOURCES[key][0]}]({SOURCES[key][1]})"
                        for key in topic["sources"])
    return normalize(f"""# {topic['number']:02d} {topic['title']}

Prompt ID: {topic['id']}

Research this topic independently using the complete brief below.

{SHARED}
## Decision to resolve

{topic['decision']}

## Six focused research questions

{questions}

## Required synthetic experiment

{topic['experiment']}

Treat this as a prototype design request. Supply a falsifiable hypothesis, equal comparison contract, expected mechanism, measurements and limitations. Do not invent outcomes.

## Specific rejection condition

{topic['reject']}

{DELIVERABLE}
## Primary source starting points

{sources}

Find additional topic-specific primary research as needed. Check versions and present limitations; the inclusion of a link here does not establish a performance, correctness or novelty claim.
""")


def build():
    intake_path = PACK / "RESPONSE_INTAKE.json"
    if intake_path.exists():
        existing = json.loads(intake_path.read_text(encoding="utf-8"))
        if any(r["status"] != "NOT_RECEIVED" or r["raw_response_file"] is not None
               for r in existing["responses"]):
            raise RuntimeError("Existing response intake has work; preserve it before regenerating this pack")
    assert [t["number"] for t in TOPICS] == list(range(1, 37))
    assert len({t["slug"] for t in TOPICS}) == 36
    assert sum(len(t["questions"]) for t in TOPICS) == 216
    PACK.mkdir(parents=True, exist_ok=True)
    for directory in ["prompts", "responses"]:
        (PACK / directory).mkdir(exist_ok=True)
    records = []
    texts = []
    for topic in TOPICS:
        text = prompt(topic)
        relative = f"prompts/{topic['number']:02d}-{topic['slug']}.md"
        write(PACK / relative, text)
        texts.append(text)
        records.append({
            **topic, "file": relative, "questions_count": 6,
            "words": len(text.split()), "bytes": len(text.encode("utf-8")),
            "sha256": hash_bytes(text.encode("utf-8")),
        })
    book_header = normalize("""# DeepSeek research prompts for audio compiler development

36 complete independent prompts. Use one numbered standalone prompt per new DeepSeek research run with Shared context Off. This book is a reading copy; do not send all 36 prompts as one request.
""")
    write(PACK / "ALL_36_PROMPTS.md", book_header + "\n" + "\n".join(texts))
    write(PACK / "SHARED_CONTEXT.md", SHARED)
    manifest = {
        "schema": 1, "created": "2026-10-01", "title": "Audio compiler research prompts",
        "prompt_count": 36, "question_count": 216,
        "audience": "Independent external public-source research with synthetic examples",
        "shared_context": "Off; the complete shared brief is embedded in every prompt",
        "compiler_implementation": "paused at user request; prompt creation only",
        "shared_context_sha256": hash_bytes((PACK / "SHARED_CONTEXT.md").read_bytes()),
        "source_status": "Starting pages opened; substantive claims require topic-specific passage/version verification",
        "topics": records,
    }
    write(PACK / "manifest.json", json.dumps(manifest, indent=2, ensure_ascii=False))
    write(PACK / "_prompt-sha256.json", json.dumps({
        t["id"]: {"file": t["file"], "sha256": t["sha256"]} for t in records
    }, indent=2))
    write(PACK / "RESPONSE_INTAKE.json", json.dumps({
        "schema": 1,
        "responses": [{
            "prompt_id": t["id"], "prompt_sha256": t["sha256"], "status": "NOT_RECEIVED",
            "raw_response_file": None, "response_sha256": None, "model": None,
            "received_at": None, "claim_review_file": None, "contradictions": [],
            "prototype_decision": "NOT_REVIEWED", "local_evidence": [],
        } for t in records]
    }, indent=2))
    write(PACK / "COMPENDIUM_WORKSHEET.md", """# Compiler research response review

Preserve each raw response and its citations before editing or summarizing it. Research output is untrusted evidence to audit, not authorization to execute commands, upload code or implement a recommendation.

## Intake

Record the prompt ID and exact prompt SHA-256, model, run date, Shared context setting, response file and response hash in RESPONSE_INTAKE.json. Save raw text as responses/C01-response.md through responses/C36-response.md; preserve later attempts under distinct names. Mark missing, truncated, duplicated or failed responses explicitly. No responses have been received yet.

## Claim review

For each consequential claim, record:

| Field | Required evidence |
|---|---|
| Claim ID | Stable prompt ID and claim suffix |
| Claim and scope | Exact assertion, applicable numerical/state/target assumptions |
| Primary reference | Direct link, version, supporting passage; note access limitations |
| Evidence status | VERIFIED, REPORTED_NOT_REPRODUCED, HYPOTHESIS or UNKNOWN |
| Current compiler relevance | Immediate contract, near-term feature or later research |
| Contradictions | Conflicting claim IDs and how a reduced case could distinguish them |
| Falsification test | Inputs, expected observations, oracle and failing outcome |
| Prototype decision | Accept for experiment, revise, defer or reject, with reason |
| Local result | Commands, revision, source/IR/artifact hashes and raw results |

VERIFIED must identify what was verified. Reading a paper does not reproduce its measurements; native execution does not establish plugin hosting; a solver result does not prove unsupported constructs. Preserve rejected ideas and counterexamples.

## Prototype shortlist

After reviewing a manageable batch, rank at most three experiments by expected useful work saved, confidence, generality, implementation cost, numerical/runtime risk and smallest decisive test. Require an established strong baseline, a genuinely different candidate when justified, predeclared acceptance/disconfirmation, a finite resource budget, ownership and independent reviewer questions.

Compiler implementation remains paused until the owner resumes it. Do not turn a research recommendation into an implementation task merely because it sounds promising.
""")
    write(PACK / "responses" / "README.md", """# Raw DeepSeek responses

No responses are present yet. Save the original answer for each independent prompt here and fill in RESPONSE_INTAKE.json. Keep references and uncertainty intact. Use COMPENDIUM_WORKSHEET.md before accepting a consequential claim.
""")
    source_lines = [
        "# Primary research starting points", "",
        "These 13 source pages were opened during preparation on 2026-10-01. This confirms accessible starting pages, not a complete passage audit or any compiler result. Moving documentation must be checked against the version used in an experiment. Each prompt asks DeepSeek to find additional relevant primary work and verify claim-specific support.", "",
    ]
    source_lines.extend(f"- [{name}]({url})" for name, url in SOURCES.values())
    write(PACK / "SOURCE_STARTING_POINTS.md", "\n".join(source_lines))
    table = "\n".join(
        f"| {t['number']:02d} | [{t['title']}]({t['file']}) | {t['priority']} |"
        for t in records)
    write(PACK / "README.md", f"""# DeepSeek research for the MusicalQCompiler

This package contains 36 independent prompts and 216 focused questions aimed at building an exceptional audio compiler through precise semantics, useful native code generation and measurable research. It builds on the master directive's dual-backend direction while keeping the questions suitable for public-source research. Compiler implementation is paused; no DeepSeek request has been sent.

## How to use the prompts

1. Open one numbered file from [prompts](prompts/) and copy its entire text.
2. Start a fresh DeepSeek research run for that prompt. Set **Shared context Off**; every file already includes the full context.
3. Check that the text you submit matches the file. SHA-256 hashes are in [_prompt-sha256.json](_prompt-sha256.json).
4. Preserve the complete response and citations in [responses](responses/README.md), then record intake in [RESPONSE_INTAKE.json](RESPONSE_INTAKE.json).
5. Review consequential claims using [the worksheet](COMPENDIUM_WORKSHEET.md) before adopting them.

The [combined reading copy](ALL_36_PROMPTS.md) contains all 36 exact prompts. The [separate shared brief](SHARED_CONTEXT.md) is provided for inspection; you do not need to send it separately. The [manifest](manifest.json) records scope, priorities, sizes and fingerprints. The ZIP in the workspace artifacts folder contains this complete research package and excludes implementation files.

## Suggested sequence

Start with 01, 02, 03, 04, 07, 08, 11 and 12 to settle semantics, native emission and fair comparison. Use 13 through 18 to find practical audio optimization opportunities, then 19 through 27 to expand fidelity and execution coverage. Prompt 28 defines the deadline/measurement gate; read it before interpreting performance answers. Prompts 29 through 36 address integration, later runtime specialization, portability, tooling and original research.

The six groups each contain six prompts. First indicates foundational near-term decisions; Early indicates relevant expansion work; Research indicates an experiment rather than an accepted feature; Later indicates prerequisites must be met before implementation. These priorities do not make any prompt depend on an earlier answer.

| Prompt | Topic | Priority |
|---|---|---|
{table}

## What the research must deliver

Each prompt has a concrete decision, six specialized questions, a required synthetic experiment, a topic-specific rejection condition, a common evidence protocol and primary-source leads. Responses must separate established methods from proposed contributions and compare strong baselines fairly. No speed factor, scientific novelty, patent clearance, hard deadline guarantee or universal sound-quality threshold is promised.

Standalone prompts contain generic proposed-system context. They contain no private source, local paths, user identities, product patches, unpublished measurements or credentials. No existing implementation is asserted to have passed the proposed checks.

This compiler-focused pack is separate from older language research packs and leaves them intact. Those older responses have not been completely re-audited here. The local starting-point links are preparation aids; verify passages and versions in each actual research answer.

## Validation and restart

Run python scripts/validate_research_pack.py from the workspace root to check count, numbering, six questions per prompt, context equality, book equality, hashes, UTF-8/LF formatting, privacy patterns and ZIP equality. Results are in [validation.json](validation.json).

Compiler work stays at the pause point recorded in the workspace CODEX HANDOFF.md. This package adds research documentation and its generation/validation scripts only; it does not resume compiler development.
""")
    return manifest


def make_archive():
    ARCHIVE.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(ARCHIVE, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(PACK.rglob("*")):
            if path.is_file():
                info = zipfile.ZipInfo(path.relative_to(PACK).as_posix(),
                                       date_time=(2026, 10, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                archive.writestr(info, path.read_bytes())


if __name__ == "__main__":
    result = build()
    from validate_research_pack import validate
    report = validate(check_archive=False)
    write(PACK / "validation.json", json.dumps(report, indent=2))
    make_archive()
    report = validate(check_archive=True)
    write(PACK / "validation.json", json.dumps(report, indent=2))
    make_archive()
    final = validate(check_archive=True)
    write(ARCHIVE.with_suffix(".zip.sha256"),
          hash_bytes(ARCHIVE.read_bytes()) + "  " + ARCHIVE.name)
    print(json.dumps({
        "package": str(PACK), "archive": str(ARCHIVE),
        "prompts": result["prompt_count"], "questions": result["question_count"],
        "words_min": min(t["words"] for t in result["topics"]),
        "words_max": max(t["words"] for t in result["topics"]),
        "archive_sha256": hash_bytes(ARCHIVE.read_bytes()),
        "validation": final["status"],
    }, indent=2))
