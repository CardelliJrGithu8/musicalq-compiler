# C068 additive symbol-type test repair

Source/file/JSON/raw-COFF/hash inspection only. No project import, test/model/helper, compiler, assembler, disassembler, linker, host or generated instruction was executed while diagnosing or authoring this repair. The failed frozen attempt and its source remain unchanged.

## Actual first compile result and cause

The first producing campaign retained two passing methods (independent oracle and source/layout/capture/history) and one failed object/assembler method. `cargo.stderr` locates the failure at the new `check_globals` assertion requiring `s.kind == 0x20` for every global. Original-object checking passed, the assembler exited0, and complete text, xdata and runtime-meaning comparisons preceded the failed trusted-object check. Final-gate errors are empty. This is an incorrect test assumption about assembler metadata; it is not evidence of a generated-code semantic fault.

Direct symbol-table inspection gives the exact role-specific pattern below. Every row has storage class2 and section .text in both objects. Names and start values agree exactly.

| Global | Start | Original type | Trusted type |
| --- | ---: | --- | --- |
| aud_query | 0 | 0020 | 0000 |
| aud_prepare | 201 | 0020 | 0000 |
| aud_reset | 440 | 0020 | 0000 |
| aud_release | 657 | 0020 | 0000 |
| aud_set_param | 834 | 0020 | 0000 |
| aud_process | 1033 | 0020 | 0000 |
| aud_query_events | 1749 | 0020 | 0000 |
| aud_process_events | 1880 | 0020 | 0000 |
| aud_completion_info_v1 | 3081 | 0020 | 0020 |
| aud_completion_read_v1 | 3237 | 0020 | 0020 |

The retained assembly has `.globl` labels without `.def` type declarations for its first eight wrappers. Both appended query leaves have explicit `.def ... .scl 2; .type 32; .endef`. This explains the mixed trusted pattern. It would be wrong to expect zero for all ten globals, accept either type indiscriminately, alter original object metadata, or relax the original writer's all-0020 requirement.

The original object is4288 bytes,14 symbols and three sections, SHA-256 `ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5`. Trusted is4391 bytes,20 symbols and five sections, SHA-256 `154ff06d160bde20e2f7d3211991102b7a257772239ed80b5fcb15910d544c29`; its .data/.bss have zero size and zero relocations. Direct retained-byte inspection independently confirms3555 equal text bytes, SHA-256 `c7f704f30fba96c506ecf40260b4696312d71752f092d7748d811ad359bd32f2`, and equal xdata `0104010004e200000107020007011300`. Both objects resolve the same six ADDR32NB meanings: offsets0/4 to .text1033/1749,8 to .xdata0,12/16 to .text1880/3081,20 to .xdata8. No machine instructions were interpreted.

## Narrow successor source

The only changed Rust source is `source-mirror-02/c068_computed_events.rs`, SHA-256 **`6e85b89495980b9a6a1e22833c2c79b684f63944845cec11d53146e2d6343d4e`**,18266 bytes. Original `source-mirror/c068_computed_events.rs` remains18023 bytes, SHA-256 `3af2df74e057d7e960b99e61268ef9569d9cd861056522f91f72a2498ac70815`.

`check_globals` gains one explicit trusted-representation Boolean. Original requires type0020 for every role. Trusted requires type0000 for precisely the eight wrapper roles and0020 for the two named completion-query leaves. Its exact-name set, start-value, section .text and storage2 predicates are unchanged. Only the two object-method call sites pass false/true, respectively. Reversing the signature/predicate/comment/call-site changes restores the original source exactly. No other test, golden, Plan/layout/fingerprint, fragment, parser, tool or preservation check changes.

The02 emitter mirror and oracle are byte copies: `native_public.rs` SHA-256 `9fbca618e395872bc29d8654f8e6012a97329c1e37a932fa6713d5495245ff39`; `c068_computed_oracle.rs` SHA-256 `1b9fa87fddc8f5f75186c7ba1a46eb9af9c8430911c460e42922dced2200f927`. No production emitter, generated original/trusted object or oracle source is changed.

Root must separately freeze/review a fresh namespace under the existing combined resource holds and select only `c068_original_event_object_matches_trusted_assembler`. The two unchanged previously passed methods remain evidenced by attempt01; they are not new02 passes. Preserve its failed Cargo streams, partial tool/object evidence, source/build/temp roots and all precompile staging/provenance records. The matching retained-reader repair must use the same strict mixed trusted map. This source repair grants no QA result, raw machine or linked-image admission, generated DSP execution, full Legacy18 or performance claim.
