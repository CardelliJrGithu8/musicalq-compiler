# C096 witness source review

Status: C096_WITNESS_SOURCE_ACCEPTED

Accepted source: scripts/c096_event_witness.py, 24,518 bytes, SHA-256 11d010305ad7617c42b3d3e9ed11545d6dd1303d2347944b8a6ba2b579151fab.

Accepted contract: docs/development/C096/WITNESS_CONTRACT_01.md, 16,229 bytes, SHA-256 1aebb4cbaa64e3eea5757d7c4fd5f3e8b6553720551026c7ab414324e164575f.

Findings: none unresolved within this source-only, six-fixed-role scope. This accepts the additive witness correction for later separately gated evaluation. It supplies no C096 measured result or execution authority.

## Narrow correction and preservation

The independently read diff changes C095 diagnostic/status names, inserts one explicit source-body read/write-footprint calculation, and replaces exactly two blanket-empty SETcc predicates. An independent exact inverse of those changes recovers the frozen C095 source bytes, SHA-256 d74ef620ba2cd232ef4de36336a283e6c012cce0858d9ecd1a6290b5f3b2174c. Positive frame logic, all four case definitions, selected-case API, causal control mappings, argument/guard/tail checks, external-image comparisons, phase ordering, mode checks, report caps and exception retention are byte-preserved apart from C096 names.

Both refusal paths retain actual normalization_events directly from the unchanged engine. There is no empty-array predicate, instruction-PC/mnemonic whitelist or default-for-absent-key inference. Validation predicates and unobservable pure-register calculations remain legal. The new check rejects actual reads or writes overlapping source-body fields, private source state, private report or saved/work FP words. It supplements the unchanged no-external-store/change and no-mode-event checks.

For late-index, the exact typed status4/external-transaction discriminator still runs before the new body-access check. A changed-object control must retain its original causal failure, not receive credit for an unrelated new guard. Capacity65 still requires status2 before list/payload dereference. Existing payload interval checks remain active for both refusals.

## Source-derived field bounds

The public layout follows the canonical C035 declarations: one Bool state and two F32 parameters for Incoming/Computed, two F32 states and two parameters for Latched, plus the four-word public header and four-word completion report. src/public.rs:77 derives these extents; public_events.rs:34-42 puts header/frame/event validation and the full offset/index preflight before source-state import. Payload/application begins afterward. This justifies excluding public bytes [S+16,S+44) or [S+16,S+48) on rejection while allowing the header at [S,S+16). This is a source-body observable boundary, not an inference from the one failed C095 trace.

Plan saved/work/report field placement is defined by src/plan.rs:240-245. src/llvm.rs:207-211 accesses the saved/work FP words only in body setup; lines280-305 place capture before deferred commits/audio and restore. Physical frame coordinates come from the pinned event-function certificates and C090 facts, not ordinary-function or Native offsets.

All intervals below are half-open byte offsets from the function-entry stack pointer K:

| Role | Certified depth | Context from live RSP | Private source state | Saved/work FP | Private report |
|---|---:|---:|---|---|---|
| Incoming O0 |312|240|[-72,-68)|[-48,-40)|[-40,-24)|
| Computed O0 |312|240|[-72,-68)|[-48,-40)|[-40,-24)|
| Incoming O3 |104|0|[-104,-100)|[-80,-72)|[-72,-56)|
| Computed O3 |104|0|[-104,-100)|[-80,-72)|[-72,-56)|
| Latched O0 |344|256|[-88,-80)|[-56,-48)|[-48,-32)|
| Latched O3 |120|0|[-120,-112)|[-88,-80)|[-80,-64)|

For each role, the candidate constants were reconciled independently with the facts' event-function fields, the exact physical structural-report SHA and its aud_process_events frame depth. The facts record is artifacts/development-C090/PHYSICAL_CONTEXT_FACTS_01.json, SHA-256 891c1c10acaf0efc527b5f18ca95c5235687986959baf910c743abaac5694084. Its six Rust source bindings remain physically exact; all six referenced structural reports retain their recorded hashes. Unused private scratch gaps and ordinary local stack spills receive no invented source-body meaning.

The implemented overlap predicate is address < base+length and base < address+width. It checks any read/write interval, including a wider access beginning outside a forbidden field and straddling it. Existing full-interval ownership independently confines accesses to the actual frame, exact read-only arg5 qword/arg6 dword windows, public extent, finite event extent and bound readonly literals. Guard/slack/query/input/event-write restrictions are unchanged. The candidate also requires supplied public/private metadata to equal its independently fixed coordinates before making a call.

## Semantics, accounting and authority

The three canonical source identities remain Incoming722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980, Computedef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9 and Latchedd52c6dc166a1e21411d39b0b9dfdb1b22155059cd570e74d34aee712fdd5b411. The unchanged literal timelines still distinguish Incoming prior quiet, Computed constant true and Latched prior acknowledgement, with raw tokens, capture-before-commit/audio and caller-mode event/public effects.

The API remains run(machine,profile,optimization,only_case=None). Selected cases retain one-call counts and 64/63/0 successful-frame counts; full roles remain four calls/127 successful frames. The witness does not itself adopt historical cases. The caller must separately authenticate the two accepted C095 prefix subrecords and source/object/mechanics, seed actual prior consumption at three calls/5,412 steps, and preserve the failed third call's 326 steps. Prospective work is 34 fresh calls and 635 fresh baseline frames, giving 36 qualifying versus 37 cumulative actual calls if completed. No future counts are measured by this review.

The C095 diagnosis is preserved in ACTUAL_FAILURE_REVIEW_01.md, SHA-256 5921b9d8cc365cc1a5529f793ed21aa2be6ea85ddabb307f14dfef60e2f5e8eb. Its correction of this reviewer's earlier absent-key inference and root's blanket-assertion endorsement remains explicit. The accepted prefix review is SHA-256 adfbfdc72ef63a0930febfb1fedb274ab7f67d019bdf39dcb639818869341a92. No missing telemetry key was interpreted as evidence of emptiness in this review.

Machine authored the retained C090 engine and both C095/C096 witnesses; independent authorship is not claimed. This review used separate source/AST/diff/arithmetic/JSON/hash inspection plus canonical Programs and source-bound physical certificates. No project module import, witness/VM call, model, compiler, linker, test, host, native DSP or campaign replay occurred. All-ten-API, external alias safety, two-bank/4096, linked-image/runtime and complete Legacy18 authority remain outside this finite source review.
