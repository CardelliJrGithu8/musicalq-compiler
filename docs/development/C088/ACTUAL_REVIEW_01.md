# C088 actual partial-result review 01

Status: C088_ACTUAL_PARTIAL_FAILURE_REVIEWED

Overall verdict: failed, with independently corroborated partial structural results. Five original profiles, fifty intended object/listing refusals and all ten primitives completed; primitive outcomes are six accepted and four refused. Latched O3 remains unadmitted. There is no complete C088 receipt or overall structural qualification.

This independent review used retained JSON/raw files, own hashes, exact artifact membership, literal/source comparison and a small raw COFF parser. Primary Intel/LLVM documentation was read for the NOP diagnosis. No project module/function, decoder/auditor, model, test, compiler/disassembler, Git or generated native code was run or replayed by the reviewer. Old sources, reviews, freezes and failed records remain unchanged.

## Actual retained results

The following five reports physically match their original object and Intel listing identities, have ten admitted function ranges each, and keep interpretation/semantic/image/runtime/DSP claims false or zero:

| Profile | Decoded rows | Text bytes | Process/event maximum stack depth | Report SHA-256 |
| --- | ---: | ---: | --- | --- |
| Incoming O0 | 1075 | 4359 | 184 / 312 | 0d2067fe3296313eb2a94f9c83f462cf217b58e7942ee3da34e117b1f6be08c0 |
| Incoming O3 | 540 | 2177 | 72 / 104 | 7cd02cbd3000adef79cf99a8461a46c38e450973d36e76392258225e1ebd64d8 |
| Computed O0 | 1063 | 4303 | 184 / 312 | d0071f42ee6dc73087626d98e4aea19d37f8baa8e55054f05e49ae28c8e576f4 |
| Computed O3 | 586 | 2420 | 72 / 104 | b00a14056b7df533795b176fb52f0de85d0f5f1609ddb9c2df05218a886a0d39 |
| Latched O0 | 1093 | 4506 | 216 / 344 | 2f450e7e0fdbc707fada1f56850c0f2b5a9b63fbd36bf6a578bac132b40add5e |

The sum is 4,357 independently bound listed/decoded rows and fifty function ranges. These are structural observations, not exercised semantic sites.

All fifty saved object/listing-control diagnostics were inspected against the frozen ten-label map: exact declared/actual stages, required causal reason fragments, refused true, physical object SHA, original object length, and synthetic-listing label agree. Five listing-only controls preserve object bytes; the other forty-five change original bytes without changing object extent. Observed stage totals are frame 25, COFF 5, stack_alias 10, listing 5 and instruction 5. No Latched O3 controls ran or earned credit.

Every primitive raw vector, listing hash and diagnostic was inspected against the frozen declaration. The six accepted outcomes are XOR, MOVZX, MOVD and three-operand IMUL destination overwrites, complete overwrite after ambiguous merge, and dead partial overwrite. The four intended refusals are POP pointer return (PC 9), ambiguous-merge reload without overwrite (PC 15), torn whole reload (PC 18), and surviving upper-fragment read (PC 18). Their exact typed alias stages and reason fragments agree. These observations confirm only the declared raw decoder/abstract-alias checks; no synthetic instruction was numerically interpreted or natively executed.

The auditor subtree contains exactly 186 files, 2,116,527 bytes: 185 completed-result artifacts (five reports, 150 control files, thirty primitive files) and FAILED_01.json. Names are exactly the expected partial set; all raw/diagnostic joins were checked. A review-only digest of the full sorted physical name/size/SHA rows is `b621e3f9abb34f360970591a598ac174625a3feb677368fbab5ebf56620acbe7` (UTF-8 JSON with sorted object keys, comma/colon separators, rows ordered by Windows Path). No child receipt or completed 216-file artifact-map verdict exists. Future reuse must bind actual per-file/report identities, not substitute the planned total.

## Exact terminal failure

`audit/FAILED_01.json`: 329 bytes, SHA-256 `0b4e74667506108e005e33a9db5a909ebb322edd19e75fc9ffb0e9f296e0e7ef`. It records the actual 5/50/10 completion counts and an instruction-stage refusal: unsupported legacy prefix at text offset 0x771. The record's generic function/PC fields are null; the causal decoder PC is retained in its reason.

The sixth input is the unchanged Latched O3 object SHA-256 `c4336c551fd9ad95960deb0963f5ed88b1e870023d79d8fb820876c0321178a6`, with listing SHA-256 `f5df5fde826ac587b68b0303db7825ec7edbcfcecf58feed0407a217260d70db`. Independent raw COFF extraction confirms exactly fifteen bytes at text interval [0x771,0x780): `6666666666662e0f1f840000000000`. The listing binds the same row as a NOP with a displayed CS-address operand. The frozen C039 padding table covers the shorter repeated-66 forms but lacks this exact six-prefix form. Its refusal is decoder incompleteness for a retained compiler-emitted padding row, not a failed completion or numerical result.

Primary reference boundaries:

- [Intel SDM NOP, table 4-12 and printed page 4-169](https://cdrdv2-public.intel.com/671110/325383-sdm-vol-2abcd.pdf) defines 0F 1F /0 padding without register changes or memory operations. Its recommended table lists forms through nine bytes; this review does not claim that table explicitly recommends the fifteen-byte prefix sequence.
- [LLVM llvmorg-22.1.8 X86AsmBackend.cpp, lines 872-940](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.8/llvm/lib/Target/X86/MCTargetDesc/X86AsmBackend.cpp) supplies the exact longer composition: getMaximumNopSize permits fifteen; the ten-byte base already begins with 66 and 2E; writeNopData prepends five more 66 bytes for a fifteen-byte instruction. This reproduces the observed six 66 prefixes followed by 2E and the eight-byte 0F1F form.

A prospective decoder extension can remain limited to this exact fifteen-byte form, preserve raw/listing binding and reject overlong, truncated and changed-opcode vectors. It must not grant arbitrary repeated-prefix permission, memory-read semantics for NOP's printed operand, or CPU/runtime qualification. Passing old profiles, controls and primitives should be retained by exact identities rather than replayed unchanged. This review authorizes no new decoder source or run.

## Command containment and final gates

Root session 10125 exited 1, completion chunk 33887e. ROOT_EXIT_01.json is SHA-256 `f268cd1aec0f67c9b315af747fbcf4406e75ffc834669c03ad2c0bb60ede3e7c`. The command result is SHA-256 `4056161595009af20433fa88b7afff76c4a86099d1db22ec62707fe34698c35e`.

The actual auditor command ran for 2.37480340001639 seconds, primary exit 1, stdout zero and stderr 3,203 bytes, without timeout or stdio overflow. One descendant remained at primary exit; tree termination was requested and cleanup verified, with empty cleanup/handle-close errors. Peak committed Job memory was 19,849,216 bytes. This was the pinned isolated Python structural command, not a compiler, model or DSP launch.

VALIDATE_POSTCHECK_01.json is SHA-256 `0d002ffd17617886fc1ef3551361c5211c3fb95618e64eb08aec31d275d24fb9`. It retains the action error with an empty final-error array. Source checks report all 361 pins and the exact C088 freeze, with the C087 seal of 24 files/241,718 bytes and all earlier preservation layers intact. The auditor, runner, helper and store-contract physical hashes independently remain at their frozen identities.

Ordinary usage was allowed at launch age 22 seconds and final age 34, reset 1793293898, no percentage floor. Resource errors were empty; retained final observations show output 2,416,769 bytes, empty T88, free C 116,288,610,304 against required 97,026,414,525, free D 999,472,357,376, and available physical RAM 38,624,206,848 against 8 GiB. These are historical actual samples, not a fresh live gate.

The campaign remains failed overall. The five structural reports, fifty intended refusals and ten primitive outcomes are faithfully retained partial evidence. They confer no Latched O3 admission, finite semantic interpretation, generated native/DSP execution, linked-image admission, external-pointer disjointness or runtime behavior claim. C086/C087 failures and C088's terminal failure must remain preserved in any successor.
