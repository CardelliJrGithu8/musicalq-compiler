# C015 independent private-context contract audit

2026-10-06. Source-grounded pre-execution audit. This review does not compile, assemble, execute a generated module, evaluate a Plan, or predict an accepted machine frame. The selected policy is explicit `Storage::Ssa` / `Layout::new_ssa` / `--public-storage ssa` for LLVM public builds. Its literal policy remains Legacy; C014 literal interning is not promoted.

## Why N + 2 words are sufficient

Let `N = plan.state_initial.len()` and `V = plan.values.len()`. The semantic/internal context remains `N + V + 2` words, with the unchanged Plan scratch offsets and descriptor. LLVM's block body already carries each transient definition as SSA. It never calls `Plan::scratch_offset`, loads a transient result from context, or stores a transient result into context. Its complete private-context accesses are:

| Access | Width | Private byte range |
| --- | ---: | --- |
| Read persistent State(slot) | 4 | `[4*slot, 4*slot+4)` |
| Deferred persistent commit(slot) | 4 | `[4*slot, 4*slot+4)` |
| Save/restore complete caller MXCSR | 4 | `[4*N, 4*N+4)` |
| Install compiler FP mode | 4 | `[4*N+4, 4*N+8)` |

`Plan::value_types` bounds every state slot by `N`, validates dependencies in definition order, checks commit types, and rejects duplicate commit destinations. All persistent reads occur among the original Plan definitions before the deferred commit loop. F32 and I32 persistent words remain four bytes. Bool reads interpret a nonzero stored word and Bool commits explicitly zero-extend to canonical i32. No state prefix, parameter pointer, eager selection, arithmetic instruction, output dependency, or commit order needs to change.

The two FP words are disjoint from all persistent slots. For `N=0`, the context still has two words and supports both FP accesses. A context alloca aligned to 16 supplies at least four-byte alignment to every access. This is a private allocation proof; it does not shrink the public instance, semantic Plan context, or runtime compiler spills.

## Ordinary and event wrapper references

`public::emit_llvm` defines the six-export ordinary wrapper. Its only context references are the entry-block alloca; exact i32 copies of all `N` public state words from instance offset `4+slot` into private offset `slot`; the private body call; and copies of those `N` words back. Parameters remain in public instance storage at `layout.parameter_offset`, and the 24-byte block view is separate. These copies preserve typed payload bits, including signed zeros and NaN payloads transported without arithmetic.

`public_events::emit` adds `aud_query_events` and `aud_process_events`. It independently creates an entry-block context alloca, copies the same prefix once after successful complete preflight, and keeps that context alive across every event segment. Each body invocation receives the same context pointer. Deferred state updates survive segment boundaries, while each nonempty body invocation saves and restores the caller's complete MXCSR word. The final prefix copy occurs after the last segment. The selected layout must control both wrapper alloca extents and the shared body's two FP offsets.

The event emitter extracts the ordinary wrapper's complete buffer-preflight region. Preserving its labels and instructions retains placement/alias validation. Existing complete event preflight precedes any parameter event writes, state execution, or output write. Same-frame events remain in supplied order. Zero frames with zero events return without processing; zero frames with events reject. Zero count continues to ignore the event pointer. These behaviors need no context-policy change.

## API and admission boundaries

`Storage::Ssa` must be rejected by both native encoding entry points even though it has no Compact certificate. Native's `compact=None` fallback emits the semantic scratch-based tick body; allowing the smaller SSA context there would place actual accesses outside its allocation. LLVM continues to reject Compact. The build API and CLI reject incompatible backends, internal ABI requests, render/check/inspect commands and unknown storage strings before output-directory creation. Existing build entry points continue to select Legacy.

The declared frame calculation can retain the existing aligned context extent plus 72 bytes, and events add 32 bytes. This is the bounded layout preflight estimate, not the actual LLVM frame. For an SSA context, its ordinary preflight admits at most `N=1002`, while event preflight admits at most `N=994`; `N=1003` ordinary and `N=995` event already cross that estimate's strict 4096-byte limit. State capacity remains bounded by the original Plan validator. Oversized persistent storage cannot be repaired by dropping transient scratch.

The eight-voice Poly has 64 persistent words: an SSA private context needs 66 words, or 264 bytes. Its original semantic context and public instance remain unchanged. The minimal context can remove the legacy 8536-byte preflight rejection, but Legacy opaque literal identities and SSA spills can still make an actual O0/O3 wrapper reach a stack-probe/helper or the strict stack bound. Any such rejection is retained, with no fallback or substituted fixture. `alwaysinline` in source is not machine evidence: object bytes must show helper-free code; linked exports/imports, prolog/epilog, actual total stack and unwind remain required acceptance gates.

## Independent negative and exact-behavior checks

- Compare normalized candidate/Legacy IR before code generation: the intended differences are only the two private FP offsets and the ordinary/event context alloca extents. Declaration, body arithmetic, literal identities, guards, copies, event segmentation, output and commits remain exact.
- Compare complete Plan descriptors, public query words, instance sizes, parameter offsets and fingerprints across storage choices. Keep inherited default full binary comparisons, not only selected function hashes.
- Test the selected malformed Layout fields and storage/certificate pairings. The existing fingerprint validator bounds its word-count prefix; this experiment does not add universal validation of every lower fingerprint bit. Reject SSA passed to either native encoder, Compact passed to LLVM, and mismatched Program/Plan at construction. Preserve explicit API/CLI failures before requested output paths exist.
- Require the structural N=0 alloca extent and both FP-offset proofs. The generated numerical matrices are the mixed F32/I32/Bool short witness and no-input Poly: exercise deferred coupled commits, coincident events and events at partition boundaries, zero calls, exact in-place/separate buffers, and complete caller MXCSR restoration. Use independently derived exact words for the short witness; identify larger Poly traces as evaluator differential evidence. The structural N=0 case does not claim generated-module execution.
- Preserve complete late-invalid-event rejection with unchanged state, parameters and output. Include invalid headers/capacity, bad frame count, misaligned/overlapping extents, ignored zero-count event pointers and the allowed readonly-input/event overlap. Do not dereference arbitrary invalid addresses in a test.
- Inspect every generated accepted O0/O3 ordinary and event processing export, including any processing export with a leaf machine form. Check linked bytes against retained objects, actual GP/XMM save/restore and unwind, each return including those before cold blocks, direct branch bounds, no imports/helpers, strict stack bound and actual aligned memory-save addresses. Other exports retain the complete PE/export placement, unwind-frame, import and object-wide no-call gates. Retain rejected objects and genuine helper relocations without loading them.

This audit supports a minimal, separate storage policy and a bounded experiment. It supplies no runtime-speed, DAW, hardware-listening, exhaustive numerical-parity, concurrency or cross-platform claim.

## Post-attempt-02 amendment: lifecycle memset inference

2026-10-06. The earlier sections remain the initial pre-execution review history. Attempt02's retained optimized LLVM IR records inferred memset extents of 264 bytes in `aud_prepare` and 256 bytes in `aud_reset`; the resulting lifecycle helper violates the unchanged object-wide no-helper gate. This is a separate lifecycle lowering issue from the processing body's private context extent. No successful repaired candidate has been verified at this amendment.

The focused repair adds the string function attribute `"no-builtin-memset"` to `aud_prepare` and `aud_reset` only when public storage is explicitly SSA. In the pinned LLVM 22.1.8 [TargetLibraryInfo constructor](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.8/llvm/include/llvm/Analysis/TargetLibraryInfo.h), the `no-builtin-` prefix marks that named library function unavailable for the selected function. The same version's [MemCpyOptimizer store handling](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.8/llvm/lib/Transforms/Scalar/MemCpyOptimizer.cpp) checks memset availability before synthesizing a memset from stores, subject to its explicit hidden override. This source inspection supports preventing the observed inference; it does not establish successful machine emission.

Every originally emitted initialization/reset store, exact numerical word, placement/header guard and return stays unchanged. Processing arithmetic, literal identities, deferred commits, FP restoration and inlining attributes stay unchanged. Legacy and Compact paths retain their original declarations and bytes. Updated IR checks may normalize only this exact attribute on the two named SSA lifecycle definitions in addition to the previously declared physical-context substitutions. A reviewed fresh attempt must still prove all inherited bytes, finite behavior and actual machine admission. Existing memory intrinsics can still lower to helper calls; this attribute is not a general no-call guarantee. The actual no-helper/no-import and exclusive stack/unwind gates remain mandatory.
