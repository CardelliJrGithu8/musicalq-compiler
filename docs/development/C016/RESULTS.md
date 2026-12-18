# C016 results: public SSA literal interning

2026-10-06. The first source-frozen campaign passes 103 release tests, all 866 inherited whole-file comparisons (536 `.bin`, 330 DLL), six complete public literal IR pairs and actual CLI/API equality. The new option is `--abi public --backend llvm --public-storage ssa --llvm-literals interned`. Existing entry points/defaults retain Legacy literals; the frontend pin remains `63963bbcaf10b6cf01e1df1909239981d4a192a1`.

## Observed admission and frames

The original C013 Poly retains 2,049 values, 64 persistent words, 37 parameters, its 420-byte public instance, the complete semantic descriptor and C015's 66-word private context. Its 361 opaque literal occurrences share four first-source exact-word representatives. All operations, deferred commits, wrappers, lifecycle attributes and FP offsets remain exact after the declared literal-only normalization.

| Poly public processing | C015 SSA Legacy total stack | C016 SSA Interned total stack | C016 outcome |
| --- | ---: | ---: | --- |
| O0 ordinary | 6,328 | 4,904 | Rejected before link/load |
| O0 events | 6,440 | 5,000 | Rejected before link/load |
| O3 ordinary | 2,216 | 792 | Accepted and executed |
| O3 events | 2,248 | 824 | Accepted and executed |

Totals include allocation and saved GP pushes. O3 ordinary is 728 allocation + 64 pushes; events is 760 + 64. O0 ordinary is 4,840 + 64; events is 4,936 + 64. The diagnostic objects contain actual E8 calls with AMD64_REL32 relocations to undefined `__chkstk`. No diagnostic O0 DLL is linked or loaded. Interning reduces O0 pressure but does not establish its admission under the unchanged exclusive 4,096-byte bound.

The exact candidate population is 13 objects, 11 accepted DLLs and 17 processing functions. Both processing exports in event images receive independent machine checks. Short O0 ordinary/events use 392/504 bytes and O3 use 168/248. Payload O0 ordinary/events use 1,144/1,240 bytes and O3 use 424/456. The CLI event image matches its API counterpart. The maximum accepted processing frame is 1,240 bytes, from the payload O0 event export.

## Numerical and structural evidence

The short recurrence uses unchanged independent C013 dyadic output/state/parameter/event words and exact C014 source reduction at three rates and six full caller MXCSR words. It covers simultaneous commits, typed state/conversions, event coincidences, zero/whole/partition/single-frame callbacks and separate/in-place/direct/splitter routes. The payload is a verified matching raw Program+Plan with 36 nodes/states and one parameter. It preserves 15 distinct raw keys repeated in reverse, including signed zero, subnormal extent/sign and distinct quiet/signaling NaN payloads; five independently specified nearest-even/FTZ/DAZ arithmetic results and exceptional event/parameter/output words pass at 48 kHz under all six caller modes. No source syntax for NaN payloads or NaN arithmetic is claimed. Poly's selected three-rate sixteen-frame reference remains an evaluator differential, not an independent oracle.

All six full IR pairs permit only duplicate literal setup removal and Constant operand remapping. Short/Poly Legacy IR is additionally identical to archived and regenerated C015 controls. The full public declarations, lifecycle, pointer/event guards and wrappers are unchanged. New candidate traces/reset execute directly; inherited Legacy tests supply runtime late-invalid-event and broader raw guard evidence, connected to the candidate by exact wrapper conservation. The existing obsolete SSA+Interned rejection row intentionally now selects Legacy+Interned. No old expected word or historical record is rewritten.

The root machine report checks linked instruction extents/direct branches, actual prologs/every return, GP/XMM preservation, aligned MOVAPS slots, unwind, exports and absent imports/helpers. Its narrow adapter reuses the unchanged C015 PE reader and separately binds the adapter, dependency and decoder. The producing record binds 129 frozen source files, 4,656 local artifacts, 323 historical evidence files and the archived producing CLI. The incoming 216-line Claude handoff is retained in a separate local checkpoint; its branch, cap, pin, lanes, parameter and compile-time claims are not adopted.

## Retained records and limits

- [Execution record](evidence/validation.json): `56718b885d274bb3fdf5824234b263ba456562a5cc647c3da8bfc12403fb505c`
- [Root machine report](evidence/root-machine-check.json): `df4950bcfb9acfb00f5d97ae0b2138b11ce414cf6e844fd6f68a791905b8f41c`
- [Independent source/final review](INDEPENDENT_REVIEW.md)
- [Declared protocol](EXPERIMENT.md) and [witness specification](held-out.md)
- Archived CLI: `artifacts/development-C016/attempt-01/compiler/audioc.exe`, SHA-256 `00ad2774c28486570c4446a0aa00e2be9c9fcd51b8a1f9f7dbc134a5745669db`

Root retained-data validation and final independent retained-data review pass. The independent machine report is `3e99547b4139433303e31210e62e7c71d4517ef87886005c7592b84c530d4e9d`; the independent source/data/IR report is `34966842cc337ac8e06d2287eb74a4b7d8f06839422611f56073da65514336a4`. Both successful read-only reader sources are retained and bound separately. Code/evidence checkpoint `7e42781e3fef6f53c8d3b42d37833dafddbee105` passes the complete source/evidence Git binding. [Delivery record](evidence/delivery.json) accompanies a documentation-only follow-up. Stack reduction is an observed storage/admission result, not runtime-speed evidence. Speed, deadlines, exhaustive language parity, exceptional Select-arm coverage, DAW/KEEL, listening, concurrency and cross-platform execution remain unverified. Preserve both genuine Poly O0 rejections. No timing repeat, alternate workload, pin change or fallback is used.

Rollback can use the archived C015 CLI or restore only the three production files from `94f9d80`; preserve the handoff and all evidence. Incoming handoff checkpoint: `1c01acf`. The next bounded question can review the reported tick SLP compile-time proposal before adopting any attribute or measuring benefit; public O0 admission remains a separate unresolved storage question.
