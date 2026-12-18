# C098 independent contract review

Status: C098_CONTRACT_SOURCE_ACCEPTED

Accepted contract: `CONTRACT_01.md`, 8,732 bytes, SHA-256 `b35de9a9dfb2b52a52d15a94698a6b9e80d028584b52b5914275278656d5916a`. The initial read was SHA-256 `b86794072ccc26e600233a8f9e05e5be1d87812ae2b547f78554288f46f8d63a`; root then adopted the two precisions recorded below. No material contract finding remains. This is a source/design review, not acceptance of an implementation, LLVM module, machine artifact or runtime campaign. The reviewer proposed the earlier entry-based scope but is not authoring the C098 processing implementation or CLI/tests.

## Resolved resource precision

The amended contract now states that a fixed-length `alloca` must not be admitted merely because its length is constant. The report must compare actual selected-entry/reachable-helper allocation element types, counts and byte extents with the certified generator's context/block contract, with checked arithmetic and alignment. An unexplained or over-contract allocation must block admission. Report those actual fixed IR allocation bytes separately from `Layout::frame_bytes` and `event_frame_bytes` bookkeeping.

The current event generator emits exactly a context array of `layout.context_words(plan)` i32 words, aligned16, and a24-byte block, aligned8 (`src/public_events.rs:33`; corresponding ordinary wrapper at `src/public.rs:259`). This is a concrete source-bound allocation contract, not a measurement of LLVM's eventual stack frame. A valid-form changed-IR control that increases an allocation or adds a new fixed allocation should demonstrate the refusal, alongside the already planned dynamic-allocation control. Without that join, a new large fixed allocation could coexist with unchanged small declared layout facts and still be described as permitted.

## Resolved positive-suite clarification

The amended contract explicitly counts reached intrinsic calls, not declarations. `src/llvm.rs:140` unconditionally declares constrained arithmetic intrinsics, even when a selected body does not call them. Incoming, Computed and Latched should establish their actual private-body edge, memory operations and scoped asm effects. `docs/development/C053/fixtures/dyadic.aud` supplies real Add/Mul/Sub/Compare calls for the constrained-FP part of the suite. The contract's reference to nonempty body/intrinsic effects applies to those actual fixture facts, rather than requiring every simple C035 fixture to execute declared arithmetic intrinsics.

## Scope assessment

The remaining contract is coherent and useful. The public API accepts a Program, derives the existing Plan/Layout certificate and obtains actual module text from the Program-only facade (`src/lib.rs:89`). The selected `aud_process_events` really calls `mq_public_body_v1` (`src/public_events.rs:53`), so transitive discovery can exercise actual generated edges rather than certify a call-free Plan enum. The retained immutable module text and descriptor permit independent byte/identity checks without pretending that JSON is executable-artifact authority.

Adapting the narrow C083 function/block inspection seam while leaving its frozen tests unchanged is reasonable for this explicitly compiler-generated format. It must consume every reachable instruction or fail unknown; it must not treat declarations, unfamiliar call forms, unknown asm or malformed/duplicate boundaries as proof of a safe body. Exact supported constrained-intrinsic signatures, metadata/call forms and current asm templates matter. The planned allocator, unresolved-body, indirect-call, unknown-asm and missing-progress controls are meaningful propagation tests on real emitted text. Their private seam is not public arbitrary-LLVM validation, and those controls do not establish a general LLVM parser or verifier.

The bounds are correctly scoped: public event frames/count4096; zero frames with nonzero events violates the proposed profile; the internal host's event bound1024 is separate. `src/public.rs:22` checks event bookkeeping plus32 below4096, while `Layout` explicitly leaves actual LLVM machine-frame admission to separate object/image evidence. Request classification is an admission-policy result, not a simulated runtime status or a proof that all arbitrary CFGs terminate.

Recognizing bounded private allocation and scoped MXCSR save/work/restore as effects is accurate. The report must preserve the prepared-instance, buffer/event-ownership and versioned generator-loop assumptions, and must not infer a pointer/alias proof from SSA names. Unknown blocking admission, violation precedence and truthful nullable locations are appropriate. Setup, compilation, loading, backend helpers, linked imports, actual stack, concurrency and realtime/deadline guarantees remain outside the admitted profile. Existing dependency analysis and default compiler emission/refusal behavior stay unchanged.

Only current source/contract/fixture text was read. No project function, emitter, compiler, test, model, guard, loader or native campaign was executed. No production source or historical evidence was modified.
