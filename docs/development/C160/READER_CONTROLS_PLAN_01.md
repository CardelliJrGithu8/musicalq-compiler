# C160 targeted actual-capture controls plan

**Unbound plan only.** No control script, actual capture, synthesis or campaign is created or invoked here. The accepted reader is [c160_keel_reader.py](../../../scripts/c160_keel_reader.py), 17,247 bytes, SHA `42ac4e830b6be43e280bc2dbdc9f288fb41714656c72026a271c7070d63a564b`; [source review](REVIEW_READER_SOURCE_01.md) and [reader contract](READER_CONTRACT_01.md) define its finite scope. CPP/build/runtime reviews and exact new executable, capture and provenance bindings remain separate pending prerequisites. Overall goal remains active.

Use only one later accepted **actual** 1,726,912-byte capture. Require its externally supplied SHA-256 and Native-process provenance identity before reading it as control input. Preserve the complete baseline bytes and accepted verdict first. Then make exactly twelve independent copies; each starts from that unchanged baseline, never from another mutant. For every copy, exclusively save the full bytes, exact edit ledger (offset/before/after), and reached exception/verdict before testing acceptance. Preserve partial outputs on any unexpected result; do not retry, rebase a mutant or silently substitute another predicate.

## Twelve selected faults

Record numbers are one-based. Word offsets are relative to each 12,696-word record; the absolute byte offset is `256 + (record-1)*50784 + 4*word`. Every listed original value must first match the real capture and the baseline reader verdict. All identities and actual before-values remain unbound until that capture exists.

| Fault | Actual-copy edit | Intended reached predicate |
|---|---|---|
| Recalled Control value | Record10, word65: recalled gain `3e800000` → old gain `3f800000` | `record 10 complete Control after` |
| Actual load result | Record10, word7: successful Status bool1 → 0, with other evidence retained | `record 10 complete operation/status/decode/current-Native validity` |
| Published load count | Record10, word67: count1 → 0 | `record 10 complete Control after` |
| Existing memory wrongly reset | Record17, word1221 (`Native-before A`, guarded memory): `3e400000` (3/16) → `80000000` | `record 17 complete both-instance Native before` |
| Duplicate wrongly copies history | Record14, word8943 (`Native-after B`, guarded memory): `80000000` → `3e400000` (A's current3/16) | `record 14 complete both-instance Native after` |
| Audio target fails to refresh | Record26, word89: target `3e800000` → `3f000000` | `record 26 complete Audio after` |
| Lane changes before tick | Record26, word192: held Lane `3f000000` → recalled `3e800000` | `record 26 complete both-instance Lane` |
| Load clears retained inbox | Record30, word91: inbox size1 → 0 | `record 30 complete Audio after` |
| Retained second point lost | Record31, word193: Lane at local1 `3f800000` → first-frame recalled `3e800000` | `record 31 complete both-instance Lane` |
| Stale fields mislabeled current | Record10, word10: current-Native-validity0 → 1 | `record 10 complete operation/status/decode/current-Native validity` |
| Future control loses causal change | Record7, inline blob byte `4*11640 + blobLen-8`: integer-version low byte2 → 1; all reported SDK facts/status remain intact | `record 7 exact canonical future-version change` |
| Capture truncation | Remove exactly the last four bytes from a separate complete actual copy | `exact complete capture extent` |

These are twelve distinct witness obligations, not twelve independent machine-code failures. The gain/count/status edits deliberately target separate publication and decision facts. The Audio-target and Lane edits distinguish immediate target refresh from held unaligned rendering. The inbox and local1 edits distinguish queue retention during load from its later consumed sample. The duplicate mutation changes only B's preserved fresh memory; it does not alter the real canonical chunk or serialize A's state.

## Bounds and acceptance

The version mutation derives `blobLen` from the bound actual record only after confirming role3, length equality to the retained saved role, KLST framing, and exact original saved→future relation. It changes only that single recorded byte. This challenges the reader's narrow causal-byte check, **not** an independent full codec oracle, re-encoding operation or SDK refusal test.

Every mutation must raise the reader's `ValueError` at the named causal predicate, with its exact reached diagnostic saved. A generic extent, primitive-source hash or unrelated metadata refusal is not credit for a different fault. The untouched baseline must remain accepted and its external SHA unchanged afterward. One truncation challenges the new exact capture framing; repeating the old suffix/header/parser matrix adds no new recall obligation and is omitted.

Thirteen retained captures (baseline plus twelve faults) have an upper logical-byte bound of **22,449,856 bytes**; the truncated copy is four bytes shorter. Edit/verdict/summary files require their own finite inventory in the later concrete plan. This is prospective retained-output accounting, not an implemented recursive disk quota. The later campaign is pure retained-data analysis: no compiler, qualifier, SDK encode/decode, Host, DLL or DSP call, no source mutation and no runtime replay. Root must bind the actual inputs and review the eventual focused script/process plan before dispatch under the existing resource policy, with no percentage floor. C158/C159 remain sealed.
