# C018 independent copy-pointer contract audit

2026-10-07. Read-only diagnosis of the exact retained C016 public LLVM SSA + Interned Poly O0 objects, followed by review of the selected source intervention. No compiler, assembler, evaluator, test or generated module was run for this audit. Retained object bytes and existing disassembly were read directly. The intervention is a hypothesis about selected O0 machine admission, with no performance criterion.

## Retained failure is larger than the private context

The unchanged Poly Plan has 2,049 values, 64 state words and 37 parameter words. C016's explicit SSA private context has only 66 words: 256 bytes of state plus saved MXCSR at 256 and mode MXCSR at 260. Exact-word interning leaves four opaque F32 setup representatives. Nevertheless the ordinary O0 function has a 4,904-byte total frame and the direct event function has a 5,000-byte total frame. The private context size is not an actual LLVM frame bound.

The following complete object hashes were independently recomputed and agree with the retained C016 execution/root machine records:

| Object under `artifacts/development-C016/attempt-01/regression/public-literals/poly` | SHA-256 |
| --- | --- |
| `interned-O0-ordinary/public-llvm.obj` | `923cfce99ba018764c1aea096138ac48047c141e222d83daf4df2481282f72c8` |
| `interned-O0-events/public-llvm.obj` | `adcd81d287656c2547c0d3a80e8608b2ac19654d32d5f0dbd5185e86b78b6158` |

Independent read-only parsing of standard AMD64 COFF symbol/section/relocation and `.pdata`/`.xdata` bytes confirmed:

| Processing function | Object text extent | Prolog allocation | Pushed GPR bytes | Unwind total | Probe relocation |
| --- | --- | --- | --- | --- | --- |
| `aud_process`, either object | `[0x9e0, 0x9af4)` | `0x12e8` = 4,840 | 64 | 4,904 | `0x9f2`, AMD64_REL32 to `__chkstk`; preceding opcode E8 |
| `aud_process_events`, event object | `[0x9b90, 0x12ffb)` | `0x1348` = 4,936 | 64 | 5,000 | `0x9ba2`, AMD64_REL32 to `__chkstk`; preceding opcode E8 |

Both functions push RBX, RBP, RDI, RSI and R12-R15 and save XMM6-XMM15 in 160 bytes inside the allocation. The 113-byte prologs and unwind operations independently account for the same totals. These are genuine unlinked helper/probe failures, not disassembler call-target guesses. C016 preserves them without linking/loading; C018 must preserve their bytes and rejection outcomes.

## A concrete wrapper contribution

`src/public.rs` emits `%pubN` and `%ctxN` during copy-in for every public state word. After the entire inlined `mq_public_body_v1`, it reuses both pointers for copy-out. `src/public_events.rs` creates its corresponding pointers in `execute`, after whole-list event preflight, and retains them across segment traversal/body execution until the final `finish_copy`. Each source pointer is therefore live from copy-in until copy-out, even though its address is a constant offset from an unchanged base.

The retained O0 machine listings show all 128 derived pointers in separate contiguous eight-byte homes:

| Function | 128 pointer homes, inclusive starts | Physical span | Private context extent | XMM save extent |
| --- | --- | --- | --- | --- |
| Ordinary | `rsp+0xce8` through `rsp+0x10e0` | `[0xce8, 0x10e8)`, 1,024 bytes | `[0x1130, 0x1238)`, 264 bytes | `[0x1240, 0x12e0)`, 160 bytes |
| Direct events | `rsp+0xd10` through `rsp+0x1108` | `[0xd10, 0x1110)`, 1,024 bytes | `[0x1190, 0x1298)`, 264 bytes | `[0x12a0, 0x1340)`, 160 bytes |

For example, ordinary copy-in at text `0xd7d` saves the first public pointer at `rsp+0xce8`; `0xd91` saves the first context pointer at `rsp+0xcf0`. Copy-out reloads those exact homes at `0x95e2` and `0x95ea`, then loads/stores their state words. Event copy-in similarly saves the first pair at `0xa137` and `0xa14a`. A direct scan of the retained copy-in sequences found 128 distinct stores, contiguous by eight bytes, for each function. The contexts and XMM regions are disjoint from these homes.

This is not the whole frame. Ordinary processing also contains 2,477 scalar `movss` instructions referencing RSP, plus Bool/i32/pointer spills, loop/control bookkeeping and the 24-byte block record. Direct event processing has the same 2,477 scalar RSP `movss` instructions and additional event bookkeeping. These counts describe static retained instruction occurrences, not dynamic work, spill lifetimes or a speed measurement. The lower allocation region contains substantial additional scalar spill storage; it is not fully assigned to individual source values by this audit.

The observed 1,024-byte pointer region exceeds the 808/904-byte differences between the old totals and the 4,096-byte boundary. That motivates a smaller source intervention before changing value storage. It does not prove that a newly compiled frame will shrink by exactly 1,024 bytes or satisfy the strict below-4,096 gate: allocation, alignment, register use and other spills can change.

## Selected single intervention

Add an explicit public LLVM option `LlvmOptions::recompute_copy_pointers`, default false, exposed as `--public-llvm-recompute-pointers on|off`. Enabled is valid only for public LLVM SSA build. The existing SSA + Interned baseline, and all old public/internal/native options and defaults, remain unchanged. Literal policy is held fixed within each comparator pair and has no new scope promotion.

For each enabled copy-out slot, in both the ordinary wrapper and event `finish_copy`, emit two fresh non-inbounds i32 GEPs immediately before the existing copy load/store:

```llvm
  %copy_ctxN = getelementptr i32, ptr %context, i64 N
  %copy_pubN = getelementptr i32, ptr %state, i64 4+N
  %nextN = load i32, ptr %copy_ctxN, align 4
  store i32 %nextN, ptr %copy_pubN, align 4
```

Here `N` and `4+N` are schematic numeric slot constants, not literal LLVM expressions. Keep every existing copy-in definition/instruction. Only the copy-out load/store pointer operands change, with fresh names that cannot collide with old values. This shortens the source use ranges of the old derived pointers; whether LLVM removes their observed homes is the machine-code hypothesis.

The new public option must be explicitly threaded through the ordinary/event emission entry points and build entry point. All existing API wrappers delegate false, including existing `build_with_literals` and old event emitters. Direct emission must reject enabled Legacy/Compact layouts; build must also reject enabled Native/NativeAllocated before output-directory/tool creation. CLI on must reject internal ABI, non-LLVM, non-SSA and non-build requests before source reading/output/tools. Invalid/missing values remain explicit errors. Explicit off preserves compatibility and may be passed on existing scopes as a no-op. Enabled metadata may disclose the exact copy-out policy only; it is not a frame proof.

## Why this preserves the source computation

The new addresses are the same i32 GEPs from the same `%context` and `%state` bases with the same constant offsets as copy-in. Neither base is reassigned. Entry allocas, public state size/fingerprint/parameter offset, private `N+2` context (66 words for Poly), FP-word offsets and all existing placement/preflight guards remain unchanged. GEPs remain non-inbounds, so the intervention adds no new inbounds promise. No pointer arithmetic is substituted with floating operations.

Copy-out remains on the same successful path after the last body invocation and FP restoration, in the same slot order. Its i32 loads/stores and four-byte alignment are unchanged. They transport the exact raw state words for F32, I32 and canonical Bool, with no added comparison/conversion/canonicalization. The body retains ordered constrained operations, eager Select, original old-state reads, deferred typed commits, input handling and output. Event consumption, same-frame order, partition boundaries, parameter writes, late-invalid-event preflight and buffer alias rules remain unchanged. Zero/invalid paths still bypass copy-out.

This reasoning covers the current immutable-base wrapper contract. It is not a concurrency or arbitrary-pointer guarantee, nor a reason to weaken actual ABI/unwind validation. Candidate complete descriptors establish semantic Plan identity; raw object/DLL bindings and executed witnesses establish separate selected executable evidence.

## Exact controls before admission claims

For every declared structural case, retain complete off/on ordinary/event IR with exact same SSA context and literal choice. Independently form the expected candidate by inserting the two fresh constant GEP lines at each actual copy-out slot and replacing only those two copy-out pointer tokens. Compare full modules byte-for-byte. A body-only comparison would miss wrapper/guard drift; unrestricted token replacement would hide copy-in changes. There must be no other instruction, declaration, attribute, body, guard, lifecycle or query change. The event module contains both processing exports, so both copy-outs must be covered.

Bind exact Plan dumps/descriptors, state/parameter layout, literal occurrence/representative lists, alloca counts, MXCSR offsets and full original source. Keep C016 Poly8, the pinned frontend/LLVM/target, O0/O3 flags and no-helper/no-import/below-4,096 stack gates. Require all inherited complete default `.bin`/DLL controls and explicit option-off emission equality. No frontend/resource bound, probe, optimization, voice-count or workload substitution belongs in this slice.

The candidate's fixed ordinary/direct-event O0 outcome must be measured from its actual object and, only after helper admission, linked image. Read all processing extents including leaf forms, real helper relocations/calls, complete stack extent including saved registers, GP/XMM restoration, unwind, bounded branches and returns. An absent probe string or a declared frame estimate cannot replace this. Preserve every failed object/log/outcome without linking/loading a rejected image. O3 remains a required admitted comparator under its unchanged gates; source inspection cannot promise identical O3 frames or machine bytes.

Selected runtime witnesses must check exact output/state/parameter words, old-state/deferred commits, Bool/I32/F32/Select/conversion behavior, ordinary/direct/in-place event routes, partitions/zero calls, rates and all six complete caller MXCSR words. Independently specified exceptional raw transport remains separate from FTZ/DAZ arithmetic controls and Plan differentials. No compiler timing or callback timing is a success criterion here.

## Deferred materialization alternative

The current offline allocator is `compact::Context`, not `Schedule`. It computes closed source-order intervals, pins every commit/output through terminal `END=N`, reuses the lowest free slot only when the old last use is strictly before the new definition, excludes persistent state/FP words and binds the complete descriptor. The retained Poly certificate has 84 scratch words, hence 150 private words and FP offsets 592/596. Independent C013 tests check overlapping lifetimes, extent and malformed certificates.

An explicit LLVM materialized path could use that certificate: immediately store each definition to its assigned word, reload every operand by its original Plan occurrence, retain all source-order operations, encode Bool as a canonical i32 and keep output/commits pinned. Interned literal setup could remain shared, but each original constant occurrence would still need its own scheduled materialization; mapping all scratch references to first representatives would invalidate the original intervals. Eager Select's condition and both arms must stay live through the definition's result store. Persistent updates must remain deferred.

That strategy would change private context from 66 to 150 words and add volatile value loads/stores throughout the loop. It may shorten SSA value ranges, but volatile instructions do not bound compiler spills by themselves and could add address/temporary pressure. It requires a distinct full lowering/extent/numerical proof. The selected pointer-recomputation experiment already targets an independently identified 1,024-byte wrapper region while leaving that computation/context intact, so materialization is deferred rather than combined into C018.

This audit establishes a concrete retained contributor and a falsifiable single-source intervention. It establishes no candidate compilation, successful O0 admission, runtime speed, default promotion, broad numerical/ABI parity, hard realtime, DAW/KEEL, listening, concurrency or cross-platform result.
