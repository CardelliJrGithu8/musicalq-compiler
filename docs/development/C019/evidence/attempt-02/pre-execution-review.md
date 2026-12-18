# C019 independent source and evidence review

C019 asks whether a rejected public object can explain its helper call and frame pressure before linking while preserving existing compiler behavior. The intervention is diagnostic reporting. It does not select an optimization, expand the supported object format, increase a stack bound, or establish runtime performance.

## Pre-use requirements

- Retain the existing disassembly `call`/`callq` rejection, import rejection, linked PE verification, and exclusive 4,096-byte public stack bound. Preserve the existing helper-error substring used by callers and regression tests. No option or optimization fallback follows a diagnostic.
- Report the private context estimate separately from object unwind allocation and nonvolatile pushes. Allocation plus pushes must equal the reported unwind total. COFF unwind data alone is not an independent verification of actual prologue and epilogue instructions.
- Classify a stack probe only when a disassembler-confirmed direct call has a matching E8 displacement relocation of type `IMAGE_REL_AMD64_REL32`, a zero stored displacement addend, and an undefined external `__chkstk` symbol. A general external target, indirect call, unresolved call, and malformed/unsupported object must remain distinguishable. An unrecognized diagnostic cannot turn a call rejection into admission.
- Resolve standard AMD64 COFF section/symbol/relocation backing with checked ranges. Primary symbol indices must be distinguished from auxiliary records. A `.pdata` word may reference a section symbol plus a nonzero addend, rather than a named function symbol. BigObj and unsupported unwind forms require explicit diagnostic failure instead of invented totals.
- A report is a retained pre-link observation. A successful report is not a linked-image admission certificate. Rejected controls must remain unlinked and unloaded.

## Bounded validation

Freeze implementation, tests, protocol, tools, and retained control hashes before the root-owned release suite. Preserve every failed attempt. The existing full regression suite and inherited whole-binary bindings cover generated behavior; no extra audio numerical or timing campaign is required for reporting code.

Direct raw-object controls must include C016 Poly O0 ordinary/events with proven `__chkstk` calls and unwind totals 4,904/5,000, a retained C015 actual `memset` helper rejection, and accepted C018 Poly O0 ordinary/events with totals 3,848/3,944. Include an accepted Native object if the new reporting path covers Native. Independently read original object bytes, compare reported symbol/relocation classification and allocation/push totals, and confirm rejected controls have no DLL. Parser tests should exercise truncation/overflow, auxiliary targets, malformed strings/relocations, unsupported object/unwind forms, and unclassified calls without mirroring the production parser.

The final reader must bind immutable archived sources, controls, producing records and reports. Mutable current source names, current target executables, and the growing handoff must not appear as durable evidence identities. Current sources may be checked against their archived hashes during review. No independent reader may compile, assemble, link, load, or execute generated native code.

## Precompile source findings

The reviewed implementation adds a retained `.object-diagnostics.json` observation before the unchanged disassembly call gate. It does not edit LLVM/native generation, change option defaults, or make diagnostic parser success an admission requirement. Parser failure emits `status: unavailable`; any decoded call still fails the old gate. Existing import and linked PE checks remain after linking.

The structured fields explicitly state `stack_source: coff-unwind`, `machine_instructions_verified: false`, and `linked_image_admission: not-checked`. Raw matching bytes and relocations establish direct call targets. Unsupported, ambiguous, or unmatched call targets stay unresolved. Fixed-frame totals separate allocation from pushes and do not add save-slot widths again.

Review caught and resolved duplicate-section-name handling, overlap checks keyed by section names, REX-prefixed indirect-call classification, and a retained event control that initially selected the ordinary function. The current source keeps section identity by index, requires a unique executable listing section, recognizes matching prefixed FF indirect calls, and checks the event control against `aud_process_events`. Tests also distinguish mismatching listings and actual auxiliary-symbol targets.

An independently authored raw reader inspected original C016 ordinary/event objects, original C018 LLVM ordinary/event objects, the C015 lifecycle helper object, and a C018 Native Compact event object. It found the planned 4,904/5,000 and 3,848/3,944 processing totals, `memset` prepare extent 40+16=56 and processing extent 2,152+64=2,216, and Native extents 680/712 with no pushes. This preliminary observation used raw bytes only; it did not invoke compiler tools or generated code. Final report comparison and durable evidence binding are still required after the root-owned campaign.

## Pre-use acceptance

`C019_SOURCE_PROTOCOL_ACCEPTED` — 2026-10-07. Reviewed `src/public_object.rs`, the small `src/public.rs`/`src/lib.rs` integration, the seven handwritten diagnostic tests, the offline inspection example, `EXPERIMENT.md`, `CONTRACT_AUDIT.md`, and the producing recorder/read-only validator before the first campaign.

The tool-freeze gap was repaired before execution: the recorder now binds the exact LLVM executable identities against C018, confirms PATH resolution, records versions/hashes before predecessor validation or code generation, retains that record, and checks tool bytes again afterward. Source/archive equality, complete predecessor binary/emission equality, six original raw controls, sidecar structural checks, no-link evidence for helper rejections, and repeatable report/selected normalized-object comparisons are predeclared. The corrected command-log check uses the actual quoted `/dll` argument.

The planned 116-test single-threaded locked/offline suite and 949 inherited binaries (585 bins, 364 DLLs) are sufficient for this reporting-only change. The six independent raw controls test the new report facts. No additional performance, generated-code numerical, or machine-instruction campaign is warranted. The final retained-data comparison remains pending; this marker authorizes the bounded protocol and does not claim successful execution.

## Renewed pre-use acceptance after retained attempt 01

`C019_SOURCE_PROTOCOL_ACCEPTED` — renewed 2026-10-07 after reviewing `attempt-01/status.json`, `cargo-build.log`, and `ROOT_CAUSE.md`. The attempt passed LLVM version/identity and historical C018 validation, then Cargo exited 101 while resolving the pinned local Git dependency in offline mode. Compilation and test bodies did not start. Independent hashing confirmed all 141 producing source bytes and all 141 archived copies unchanged, together with all four retained command logs and their exit codes.

No source, test, oracle, collector, dependency pin, lockfile, numerical expectation, or admission gate is changed. A fresh numbered attempt may run the same offline/locked campaign through the authorized elevated process path. A process-access cause is still a hypothesis until that unchanged campaign succeeds; elevation is not evidence of compiler correctness. Preserve attempt 01 and bind its status, logs, source snapshots, tool record, and cause note in the final independent evidence receipt.

## Renewed pre-use acceptance for exact REL32 target correspondence

`C019_SOURCE_PROTOCOL_ACCEPTED` — renewed 2026-10-07 after the separate precompile REL32 finding. A nonzero stored displacement addend refers to the external symbol plus an offset, so it does not establish the exact named routine. Reviewed the narrow production zero-addend predicate, the independent matching-byte/listing mutation added to an existing test, and the updated experiment/contract wording. Such calls preserve their symbol/relocation metadata but remain unresolved and rejected. The independent raw reader now requires the same exact-target fact.

This refinement follows the retained environment failure and precedes every C019 compilation/test body; it is separate from the access hypothesis. Attempt 01's original sources stay archived. Accept a fresh source freeze for the same seven diagnostic tests, full 116-test suite, 949 inherited binaries and six genuine raw controls. Expected genuine control totals, emitted bytes, defaults, dependency pin, numerical behavior and all admission gates remain unchanged.
