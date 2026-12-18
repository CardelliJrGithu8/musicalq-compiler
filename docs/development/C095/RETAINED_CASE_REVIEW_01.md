# C095 retained successful-case review

Status: C095_RETAINED_SUCCESS_CASES_ACCEPTED

This review accepts only the two completed Incoming O0 calls retained inside the failed C095 campaign: event-64 and event-63. They provide two finite interpreted cases, 127 successful frames and 5,086 instruction steps. C095 remains failed, with zero completed positive roles and zero completed changed-object controls. This record grants no new execution authority, complete-role qualification, full-module qualification, native DSP evidence or performance claim.

## Exact retained bindings

All paths below are relative to the MusicalQCompiler repository.

| Record | Bytes | SHA-256 |
|---|---:|---|
| artifacts/checkpoint-C095-01/semantics/FAILED_01.json | 527925 | 15539c51db2ddea65797c75648aa3b8e35aedbc231be69692e86865666c92a9a |
| artifacts/checkpoint-C095-01/semantics/FAILURE_WORK_01.json | 1419 | 72bc797eba9aa15ed21994ea78ed3963be62f637dc97c7a4c821648b975f0d87 |
| docs/development/C095/SOURCE_FREEZE_01.json | 207566 | 579cb3118ba323790078aacaaaff671ac2fd32d7a501a15bc589459c79fe5228 |
| docs/development/C095/ACTUAL_FAILURE_REVIEW_01.md | 7711 | 5921b9d8cc365cc1a5529f793ed21aa2be6ea85ddabb307f14dfef60e2f5e8eb |

The frozen witness is scripts/c095_event_witness.py, SHA-256 d74ef620ba2cd232ef4de36336a283e6c012cce0858d9ecd1a6290b5f3b2174c. The unchanged engine is scripts/c090_event_semantics.py, SHA-256 d03827bcd118f720b3a53b688840c61bb36e704840b1c8fef2dd9c2da0b114fe. The physical facts are artifacts/development-C090/PHYSICAL_CONTEXT_FACTS_01.json, SHA-256 891c1c10acaf0efc527b5f18ca95c5235687986959baf910c743abaac5694084.

The Incoming source is docs/development/C035/fixtures/incoming.aud, SHA-256 722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980. Its retained incoming-0-events/wrapper.obj and disassembly.stdout.bin under artifacts/checkpoint-C084-01/tests/c083-objects have SHA-256 de928dda24f7c835c0639ca1650c984e49d85cc9d7a9f0ef80084eff82a4dfdb and a1c5f744d98bfbcca11a70b9977c33d70d5f80ee6ed9228a7c6e2cd205adc1c6. The structural report artifacts/checkpoint-C088-01/audit/incoming-O0-positive.json has SHA-256 0d2067fe3296313eb2a94f9c83f462cf217b58e7942ee3da34e117b1f6be08c0.

## Independently checked retained calls

The complete active_call_records JSON objects at indices 0 and 1 were independently parsed. The subrecord hashes below use UTF-8 json.dumps(record, sort_keys=True, separators=(',', ':'), allow_nan=False). They identify complete actual call subrecords rather than only selected success fields.

| Case | Status | Calls | Steps | Successful frames | Memory events | Complete subrecord SHA-256 |
|---|---:|---:|---:|---:|---:|---|
| event-64 | 0 | 1 | 2556 | 64 | 1402 | 0dfb14dc56bd4948490de317d32272709b14d1430dd82d556c6192dfb86bef35 |
| event-63 | 0 | 1 | 2530 | 63 | 1387 | bacfc44daf9d7d3f7897829be1a04ce53fec207b464451c8679a57deb1cb09b5 |

Both calls returned normally with no exception, exact arguments and final caller MXCSR restored. The independent raw parser checked the following:

- All fourteen offset/index preflight reads precede the seven payload reads and subsequent parameter/body effects. Payload accesses use the seven exact four-byte bases; the seven ordered parameter stores occur in caller mode.
- Every frame has exactly four scalar capture words, one four-byte persistent-state commit and one four-byte audio store, in capture-before-commit-before-audio order. There are 256/252 capture stores, 64/63 commits and 64/63 audio stores. Private capture, commit and audio effects use working mode 0x9fc0.
- The first report is (1, P0, P1, 0), intermediate reports are (3, Q0, Q1, 0), and the final report is (3, R0, R1, 0), where P=(0x7f812345,0xffc54321), Q=(0x80000000,0x00000001), R=(0x7fc0beef,0xff800000). The initial zero-state import and all subsequent state commits match the canonical Incoming transition.
- Public state/report publication follows final audio and the last actual caller-mode restoration. Event payload reads and parameter writes remain in caller mode, including the distinct 0x1fa5 caller mode in event-64 and matching 0x9fc0 caller mode in event-63.
- Address-plus-width ownership covers the exact local frame, read-only caller arguments, public state fields and requested audio extent. Event writes, public slack/guard accesses, query corruption and writes beyond the requested audio extent are absent.
- The entire 512-byte external after-image matches independently assembled literal bytes: all public header/state/parameter/report words, all requested zero audio words, event records, query poison, eight guard words and preserved slack. The 63-frame case preserves the poisoned 64th audio word.

The actual source-quiet SETNE site at 0x101d executes 64/63 times and yields zero for the first frame and one thereafter. The complete calls contain 128/127 SETcc telemetry entries. Other SETcc operations remain recorded validation diagnostics; their presence does not itself imply source-body execution. No blanket-empty telemetry claim is used here.

The engine's trace_sha256 additionally mixes instruction observations unavailable as a complete instruction-by-instruction stream in these raw call records. This review retains that value as engine telemetry and does not claim to recompute it from memory events alone.

## Failure and accounting conservation

The actual cumulative sequence is (1 call,2556 steps), (2 calls,5086 steps), then (3 calls,5412 steps). The failed late-index-64 call consumes 326 steps and remains charged. It is not accepted as a retained positive or discarded from future cumulative accounting. The other five roles, capacity refusal and twelve changed-object probes were not reached.

ACTUAL_FAILURE_REVIEW_01.md corrects this reviewer's earlier erroneous inference from an absent old JSON normalization_events key and root's endorsement of the resulting blanket assertion. The frozen mistaken review and failed witness remain unchanged. The third call's correct status4 is distinct from the subsequent false witness refusal.

The engine and C095 witness share Machine authorship. This review is independent retained raw-data analysis, not a claim of independent engine/witness authorship or a replacement for production source qualification. Only ordinary stdlib parsing, literal construction, hashing and source reads were used; no project imports, functions, models, tests, native execution or replay occurred. No findings remain within the two-case scope. Current work stops at preservation of this review; C096 has not been started.
