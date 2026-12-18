# Next-task reassessment after C096

Status: SOURCE_INVENTORY_AND_PROPOSAL_ONLY

Recommendation: after the finite C096 case/control gate passes, implement one opt-in structured diagnostic path reachable through the existing real `audioc check SOURCE.aud` command. This is a small developer-facing improvement and reporting substrate for later processing-effect admission. It does not require completing every Legacy18/4096/two-bank cell first. C096's current source acceptance is not its actual finite gate, and this proposal supplies no implementation, test, effect, runtime or performance qualification.

## Current boundaries and reusable facts

- `src/lib.rs:25-29` exposes `Result<T, String>`. `compile()` calls the pinned frontend and immediately converts its typed `Error` to `diagnostic("source", source)`, discarding structured span/message fields before Plan lowering. `src/main.rs:6-8` then prints `error: {error}` and exits1. The real CLI reads the file at `src/main.rs:77`, invokes compilation at line90 and handles `check` at line93; public-build frontend errors are separately string-rendered at line80.
- The pinned frontend is revision `55551872c837bba9b8aef4390ea86ed459f607aa`, declared by Cargo.toml and src/lib.rs. Its source is `C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQ\.work\completion-v001-03`. Its `src/lib.rs:15-24` already supplies byte `Span { start, end }` and `Error { span, message }`; lines34-53 render a caret diagnostic. `compile()` at lines70-90 preserves a16MiB compiler-worker stack and returns one combined frontend error type. There is no public parser-versus-semantic phase tag or stable per-cause ID in that error.
- Compiler `src/plan.rs:55-57` retains `Located.span`; lines151/153 flatten span-bearing unsupported-operation errors to strings. Bounds, table verification, dense IDs, Program verification, voice verification and completion verification precede the unsupported-delay branch at lines90-106. Most later Plan verification errors at lines175-224 are strings without retained cause spans.
- Pinned frontend `src/ir.rs:104-132` gives actual spans to Node, Slot, Delay and Write; `Op::Tap(delay_index, value)` is at line67. Thus an unsupported delay can report an actual use and related declaration without guessing offsets from formatted text. Completion also has a span at lines175-181, but it need not expand this first slice.
- `src/invariants.rs:55-71` already serializes deterministic dependency facts and spans, explicitly without scheduling permission. This is a JSON/style precedent, not an existing semantic diagnostic or realtime-effect API. `tests/public_object_diagnostics.rs:111-120` tests artifact diagnostics; it likewise does not supply the missing frontend/lowering boundary.
- Pinned `source_modules.rs:221-249` and `source_map.rs:5-30` have source locations/import-chain rendering for the separate module-loading path. Current `audioc` uses single-file `musicalqlang::compile`, not that provider pipeline. SourceMap construction/normalization is crate-private. Preserve these implementations; do not introduce module resolution, change normalization or edit the read-only frontend merely to obtain this small diagnostic feature.

## Smallest concrete feature

Add an owned diagnostic value carrying a versioned schema, stable ID, severity, truthful phase, source identity/path, message, primary half-open byte span and zero-or-more typed related source labels. Add a library entry point such as `compile_diagnostic` and an opt-in flag such as `audioc check SOURCE.aud --diagnostics json`. Exact public names and IDs remain a future implementation decision, not existing capabilities.

Preserve `compile()`, `Plan::lower()` and default human output/error text/exit behavior. Use one typed internal path with legacy rendering adapters; do not parse current error strings to reconstruct codes, phases or locations. Leave existing default source-label rendering intact for byte compatibility while the new structured record identifies the actual supplied path. Do not migrate every backend Result type or add a broad dependency/framework in this slice.

Frontend errors can honestly receive a stable generic frontend-error category and phase `frontend`, with the existing Error fields retained. Do not invent a syntax-versus-semantic distinction from the message or call parse/lower outside the existing bounded compiler worker to manufacture it.

Give the existing unsupported-delay branch a genuinely specific typed diagnostic. For example, a stable unsupported-delay ID and phase `lowering` can use the actual matching Tap node.span as primary and Delay.span as a related declaration. If no tap exists, use an actual available delay declaration/write span and omit unavailable relations rather than inventing a call chain. Emit this typed case exactly where the current branch refuses: after the predecessor checks listed above. Preserve its existing legacy message `unsupported compiler feature: delay lowering; no backend fallback`. A small internal typed lowering error with an unchanged legacy adapter is sufficient; neither message matching nor earlier duplicate preflight is needed.

## Bounded proposed acceptance

Use source/library and actual CLI checks only, under a separately reviewed source/build/process/resource scope. No emitter, linker, host, DLL loading or generated DSP is required.

1. A valid existing source still passes real `check`; default output and exit code remain compatible, and no artifact output tree is created.
2. Reuse the source in `tests/conformance.rs:274-276`: `processor Unsupported { input x: f32; delay history: f32[8]; output y: f32; process { y = tap(history, 1); history <- x; } }`. Require the old API/default CLI refusal unchanged, and the opt-in structured result to identify the specific stable lowering ID, true primary source slice and actual related delay declaration.
3. Use existing invalid source patterns from `tests/conformance.rs:273` and `tests/frontend_compatibility.rs:386-400` to retain frontend error spans under a truthful generic frontend ID/phase. A declaration relation must remain absent when the frontend does not provide one; this slice must not claim complete related-cause coverage.
4. Check deterministic schema/ID fields, severity, source path, half-open byte ranges, JSON escaping and exact failure exit behavior. Include LF/CRLF, tabs and non-ASCII text before the offending token, validating bytes separately from rendered character columns. Do not normalize source behind the current frontend's back.
5. Keep raw invocation/status/stdout/stderr before assertions and compare representative legacy failures and success text. Existing capture patterns are in `tests/c083_llvm_completion.rs:57-78,158`; use the current bounded command layer rather than copying obsolete unbounded capture assumptions. Pinned `tests/frontend_diagnostics.rs:197-282` supplies useful caret/tab/long-line cases. A future implementation needs its own source review and actual tests; this inventory is not that review.

The opt-in stream/schema behavior should be specified before coding; default human behavior is the compatibility oracle. Argument/I/O/backend errors outside the selected compile/check path must remain explicitly outside structured coverage unless deliberately included, rather than mislabeled as source errors.

## Why diagnostics before a broad processing-effect checker

`src/plan.rs:33-52` has a closed, call-free instruction enum. An initial report could accurately summarize that checked Plan subset, but saying merely that its enum has no allocation/lock/call op mostly repeats an existing restriction. It does not qualify emitted helper calls, stack probes, runtime/host first use, artifact loop bounds or callback safety, and the current language path cannot supply a real supported foreign-call violation/unknown fixture without additional scope.

A meaningful effect feature therefore needs a declared processing entry, checked subset and loop/resource bounds, distinction between compiler-time work and processing effects, source-to-cause reporting, and artifact/runtime/foreign trust assumptions where applicable. Diagnostics provides immediate real check-CLI value and reusable reporting while those contracts are narrowed. Later effect summaries should report permitted/violation/unknown only within the declared model; a Plan summary is not whole-artifact or OS deadline proof. Do not invent a new language construct or callback framework just to manufacture a negative test.

## Exact inspected identities

Hashes identify the read-only inventory used for this proposal; they are not an execution freeze or permission to change the pinned frontend.

| File | Bytes | SHA-256 |
|---|---:|---|
| Cargo.toml |390|`4237a237c21ab8f358ef335def90ab868e41a297212a7c272002c6fccc0dcb87`|
| src/lib.rs |3405|`3c79025d0c79c0f3e710f6035ade58ad35500948a8e5b7ec33fa552d13c02eee`|
| src/main.rs |10547|`ebdb53456f1b1d5e84aeaffc694860b06b0656ee3377561aef7d3ab87fe20344`|
| src/plan.rs |15339|`b77734013eb7ede0dc6c03a565590f4629c03572168fa4d9e63bf436a1a157de`|
| src/invariants.rs |8018|`eb483a8ff3499b8af597da7f9c0fe04b3750d74ba088376ef4b7b9ce2183f2d1`|
| tests/conformance.rs |23184|`6e9f346355b0707f7e6eed86a7121a2ffaf8e57a2ac966058b4ba97dccf84e7c`|
| tests/frontend_compatibility.rs |39216|`ce06faa1356d308255408eebf19c76403f107987022a8ab8cc6b75ca7d64bb93`|
| tests/c083_llvm_completion.rs |30475|`790d89a3290ac63b908f10ea2b203affee80da6f51877bb801ab19dd176442d1`|
| tests/public_object_diagnostics.rs |18212|`b8b7e4a675dd9d68ce31a469cdb2561c35da68c306ad5d6efc06f4b84433df3d`|
| pinned frontend src/lib.rs |2530|`a35d60a90796e21fbbb3f954edc797776f560d332ed9b0458d6a3a8b61d91016`|
| pinned frontend src/ir.rs |37371|`85fbffe88d05aa23ed0e7304a80eb8d627a59c7ee755bce0913ff08404c93c45`|
| pinned frontend src/source_modules.rs |48335|`7af862a13d8e294f3f2ef16dafa77e8b8d0426554c4780b44247ded3c5be839a`|
| pinned frontend src/source_map.rs |6709|`3fd545c81751eb5738ea91b7ff012bb38c8a18c027604cd5457be3ee1749ea2b`|
| pinned frontend tests/frontend_diagnostics.rs |20313|`c732935ab378124369b9766e54e1b78e6884ef32f3003821999b42571a27b30c`|

Only ordinary read/hash/source inspection was performed. No project function/import, build, test, model, compiler, native host, Git operation or sanitizer probe ran. Only this planning document was written. The author owns the C096 witness and retained C090 engine; no future implementation or self-review is counted as independent verification. Hold after preserving this inventory until root selects the next task after the finite gate.
