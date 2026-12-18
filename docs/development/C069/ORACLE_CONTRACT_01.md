# C069 ComputedBody finite machine contract

This is a source-authored contract, written before C069 QA. It authorizes no
image linking, loading, host process, or native DSP execution. Root alone runs
the later bounded offline campaign. The independent witness imports no compiler,
Plan, emitter, reference backend, or auditor.

The canonical source is `docs/development/C035/fixtures/computed.aud`, SHA-256
`ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9`.
Its five source values are incoming quiet, current on token, current off token,
literal true, and positive-zero audio. The completion root is value 3, so every
successful frame captures `[3, on_bits, off_bits, 0]`, including the first frame
whose incoming quiet is false. State commits true after capture. Tokens are raw
u32 words, including signed zero, infinity and signaling/quiet NaN encodings;
no numeric conversion or floating arithmetic applies to them.

The reference C068 original object is
`artifacts/checkpoint-C068-02/tests/c068-object/wrapper.obj`, SHA-256
`ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5`.
Its 3,555 text bytes have SHA-256
`c7f704f30fba96c506ecf40260b4696312d71752f092d7748d811ad359bd32f2`.
These are qualification identities, not whole-object hash gates in the auditor;
coherent changed objects must reach the declared structural or witness obligation.

The witness's four frames and seven ordered events are literal. Their current
parameter pairs are `(7f812345, ffc54321)`, `(7f812345, 00000001)`,
`(7fc12345, 00000001)`, and `(40000000, ff812345)`. Incoming quiet words are
`0,1,1,1`, committed quiet words are all `1`, report flags are all `3`, and
audio words are all `00000000`. Same-frame duplicates apply in written order
before either parameter is read. Rebasing `[1,1,1,1]` and `[0,1,0,2,1,0]`
partitions, ordinary setter calls, and empty event lists must preserve these
source results. Returned evidence retains actual interpreted DAG, parameter,
capture, commit, audio, site and step observations rather than replaying a model.

The public accepted-header quiet boundary uses full-word NONZERO import.
Raw quiet `0,1,2,80000000,ffffffff` imports as `0,1,1,1,1`; the first completion
flags are nevertheless `3,3,3,3,3` because Computed uses literal true. Zero calls
and rejections preserve the original public raw word and prior report. Each of
the ordinary and event APIs contributes five retained positive import rows.
Computed therefore cannot expose omitted normalization or capture/commit
reordering through final public values alone. Canonical import, full five-value
DAG evaluation, capture-before-commit, event-before-evaluation and final
FP-restore-before-publication are explicit source/ABI trace obligations.

The public instance is 44 bytes, with quiet at 16, parameters at 20/24, and
report at 28..40. A protected 48-byte backing includes poison word 44. The
private context is 48 bytes: quiet 0, five DAG words 4..20, saved MXCSR 24,
configured mode 28, report 32..44. Ordinary allocates 120 bytes with its context
at RSP+64 and a four-byte small-allocation prolog. Events allocates 152 bytes,
context at RSP+96, and a seven-byte large-allocation prolog. Both contexts begin
at entry RSP-56. Event caller arguments are exactly entry RSP+40 (qword) and
entry RSP+48 (dword); other shadow/return slots have no interpreter authority.
Both exact Windows unwind records and six runtime relocations are independently
bound to function boundaries and decoded allocation/epilog bytes.

The auditor normally imports hash/origin-pinned C065 mechanisms
(`0ff18d9311fba49bb17830706b95112b571432bf9d831cd0b369d434ddbf9084`):
its source-neutral frame/CFG checker and raw instruction interpreter factory,
plus pinned C058 COFF/decoder/storage and the five C037/C038/C039/C054/C056
dependencies. It never calls C065's Incoming audit or witness, nor changes an
old module, global, class or cache entry. C069 owns structure admission,
Computed witness selection, coverage enforcement and mutation declarations.
Dependency/import failures have typed `PrerequisiteError`; incomplete exercised
instruction coverage has typed `CoverageError` retaining missing rows and the
completed witness evidence. Neither can earn damaged-control refusal credit.

The complete freshly decoded text must bind byte-for-byte to the supplied
trusted listing; every nonpadding decoded instruction must be exercised by the
finite witness. The current retained reference listing independently contains
577 contiguous non-NOP rows covering 3,555 bytes. Admission derives its count
from the actual object and requires complete visited coverage; 577 is not a
substitute for that gate. All ten exports, placements, lifecycle/query/setter
paths, whole-list invalid-tail refusal before mutation, pointer extents,
readonly aliased event storage, caller FP modes, and zero behavior are checked.
The largest positive frame call is four frames. The 4,096-event/one-frame
boundary is finite virtual interpretation, with no 64/4,096-frame host claim.

The source declares exactly 35 changed-COFF controls: 29 pass structure before
their semantic/policy checks, and six must refuse at structure. Each has one
frozen expected refusal substring. Twenty have raw-word/status/value-transfer
obligations; nine are explicitly trace obligations; six are structural. The
nine trace controls cover four import normalization changes, incomplete whole
list preflight, count-4097 dereference, readonly input stores, report-before-state
publication, and quiet-commit-before-capture. A trace refusal does not establish
a final-word numerical difference. Some raw-word changes are caught by an
earlier exact read/DAG check before their later public-word effect. No coverage,
dependency, arbitrary exception, or unmatched reason counts as a causal refusal.
Wrong-root ordinary and event controls must specifically reach
`computed completion flags expected 3 observed 1` from a false incoming quiet.

Control construction uses unique decoded instructions within their export,
checked neighboring instructions, bounded equal-extent edits, disjoint paired
swaps, and distinct changed-object hashes. Source-only raw inspection caught
that `8b8110000000` occurs both at public import and private completion in each
process. The final selector requires it immediately after the unique
`c7811400000000000000` private v4 zero store: private captures are at 0x604 and
0xb0e. The exact pre-correction draft is preserved at
`artifacts/development-C069/source-history/c069_computed_event_audit_pre_private_capture_anchor.py`
with SHA-256 `a3856b663af157070305412d1775287fac21f02146fe3b042a323d9865fb400b`.
This was a source inspection correction, not a failed QA attempt or relaxed
criterion. The paired capture/commit span is branch-free in the reference.

All reports remain finite machine/trace evidence. `runtime_evidence`,
`native_execution`, `linked_image`, full public-module authority and full
Legacy18 cell authority remain false. There is no general floating-point,
arbitrary-source, linked-image, plugin/DAW or listening qualification.
