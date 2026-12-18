# C017 independent tick attribute contract audit

2026-10-07. Read-only review of the authored `src/llvm.rs`, `src/artifact.rs`, `src/main.rs` draft and unchanged public emission boundary. This audit neither compiles nor executes a candidate. It supports the bounded experiment in `EXPERIMENT.md`; it does not establish a successful code-equality or timing outcome.

## Verified revision and source limits

The official [LLVM 22.1.8 release](https://github.com/llvm/llvm-project/releases/tag/llvmorg-22.1.8) identifies tag `llvmorg-22.1.8` and links commit [`ca7933e47d3a3451d81e72ac174dcb5aa28b59d1`](https://github.com/llvm/llvm-project/commit/ca7933e47d3a3451d81e72ac174dcb5aa28b59d1). Retained C016 tool metadata reports that same complete revision for Clang and LLD 22.1.8. This is a provenance link, not a fresh tool invocation or proof that local executables were built without modifications. The C017 execution record must independently bind the actual tool bytes, paths and version output.

Root subsequently fetched complete exact-revision SLP, LoopVectorize, LangRef and attribute-definition bytes into `artifacts/development-C017/research`; this audit independently read the relevant local regions and recomputed all four SHA-256 values against `research-sources.json`. They match. The pinned local SLP gate is at lines 23620-23622, analysis requests at 23570-23581 and `BoUpSLP` construction at 23628. LoopVectorize checks at 9820-9828; LangRef defines the contract at 2316-2326; Attributes.td defines the enum at 210 and its OR merge at 481. These locally retained bytes, rather than web reader line counts, bind the exact-source mechanism.

The earlier release-tag web rendering used different line counts, and the full-revision web reader could not fetch the large SLP file. That retrieval discrepancy does not change the locally verified gate, and those web excerpts are not a second source-byte archive. Supplemental release-tag web inspections of other pass/target/pipeline files below provide bounded wider-scope context; only the four manifest files have been independently checked against retained complete source hashes here. Actual selected compilation and code comparisons still decide the campaign.

| Retained exact-revision source | Verified SHA-256 |
| --- | --- |
| `SLPVectorizer.cpp` | `1d9b78ffbe7fc31e6888010c84c31b9ea02c704e607c5608236693f8bd8561d9` |
| `LoopVectorize.cpp` | `aa3db1d3ac882bc5e4bc1d4c8e7571fbbafa6a84c5ef11a4716b82f65fabae3c` |
| `LangRef.rst` | `0f62c10776c9017e8805e561fdfdb780cfb814d3ff509a66ca14f3900c7101c4` |
| `Attributes.td` | `98b4899c1bd5ce85acef9192a8228a8baff42e29d833a6450ba11c8ab07d9d09` |

## Attribute meaning, with explicit FP preserved

The exact-revision [LangRef, `noimplicitfloat`](https://raw.githubusercontent.com/llvm/llvm-project/ca7933e47d3a3451d81e72ac174dcb5aa28b59d1/llvm/docs/LangRef.rst) distinguishes implicitly introduced FP/register usage from operations already requiring FP. It also restricts creation of SIMD/vector operations from scalar code, including integer vectors and memory-copy/set transformations. Existing explicit FP or vector IR can still produce FP/SIMD machine instructions. This is broader than disabling SLP alone, and it does not promise integer-only code, soft float, absence of XMM registers or identical instructions.

Our tick explicitly requests scalar FP arguments/results, constrained FP arithmetic/comparison/conversion and opaque asm identities with XMM constraints. Those operations remain intentional. `strictfp`, dynamic constrained rounding/exception operands, dynamic denormal attributes, volatile typed storage, eager selection and complete MXCSR save/install/restore remain part of the unchanged emitted body. The proposed attribute neither changes the established `0x9fc0` policy nor repairs a hypothetical exceptional-value lowering defect by itself. Raw transport and independent arithmetic witnesses remain required.

The exact-revision [Attributes.td](https://raw.githubusercontent.com/llvm/llvm-project/ca7933e47d3a3451d81e72ac174dcb5aa28b59d1/llvm/include/llvm/IR/Attributes.td) defines an enum function attribute and an OR merge rule for inlining. The release [Attributes.cpp](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.8/llvm/lib/IR/Attributes.cpp) implements that rule by adding a callee's restriction to a caller during attribute merging. Consequently a future caller that inlines tick could inherit the policy. Current block/query emission contains no call to `mq_tick_v1`; maintain that source graph and verify complete modules rather than assuming function scope always survives optimization.

## Why SLP work can change, and what remains

The retained exact-revision [SLPVectorizer.cpp](https://raw.githubusercontent.com/llvm/llvm-project/ca7933e47d3a3451d81e72ac174dcb5aa28b59d1/llvm/lib/Transforms/Vectorize/SLPVectorizer.cpp) checks the function attribute in `SLPVectorizerPass::runImpl` and returns before constructing `BoUpSLP` or collecting block vectorization seeds. Its public `run` entry requests several function analyses first, then calls `runImpl`. Thus the reviewed gate avoids the subsequent tree/search work; it does not remove the pass from the pipeline or establish zero analysis cost. No time fraction, complexity law or benefit size follows from this source ordering.

Other reviewed gates demonstrate the wider scope:

| Primary release source | Relevant consequence |
| --- | --- |
| [LoopVectorize.cpp](https://raw.githubusercontent.com/llvm/llvm-project/ca7933e47d3a3451d81e72ac174dcb5aa28b59d1/llvm/lib/Transforms/Vectorize/LoopVectorize.cpp) | Exact retained source rejects loop vectorization for a function with the attribute. Current emitted tick is straight-line, so this is a broader contract limit rather than a predicted tick benefit. |
| [LoadStoreVectorizer.cpp](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.8/llvm/lib/Transforms/Vectorize/LoadStoreVectorizer.cpp) | Both reviewed pass entries skip attributed functions. This does not prove that this pass is scheduled in our actual pipeline. |
| [X86ISelLowering.cpp](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.8/llvm/lib/Target/X86/X86ISelLowering.cpp) | Restricts store merging to native integer widths and prevents some integer/store transformations using FP registers; also affects reviewed wider-integer/atomic lowering paths. Our scalar Plan has no atomic or wide-integer operation, but memory lowering still cannot be assumed invariant. |

These are bounded source inspections, not an exhaustive inventory of every consumer of the attribute. They make a tick-only compile-time experiment reasonable while making an SLP-only product claim inaccurate.

## Minimal authored scope and compatibility

The reviewed draft adds `llvm::Options { literals, tick_noimplicitfloat }`, with `Default` selecting Legacy literals and false. Existing `emit`/`emit_with_literals` and artifact build APIs delegate through false. `emit_with_options` inserts exactly one ` noimplicitfloat` token in the `mq_tick_v1` definition header. Tick body instructions, declarations and independent block emission remain the same; literal policy still applies only to block. An explicit Interned choice can coexist with the tick choice without promoting either default.

`artifact::build_with_llvm_options` rejects an enabled tick choice for both native backends before directory creation or tool invocation. Its LLVM path retains the same target, architecture, contraction and optimization flags, and both existing Clang invocations: object generation and optimized-IR emission. Query/descriptor generation, no-call check, linking and no-import check remain unchanged. Enabled metadata appends the explicit tick choice and source scope; disabled metadata retains the old text. Metadata is disclosure, not machine proof.

The CLI accepts `--llvm-tick-noimplicitfloat on|off`, defaults off, and rejects on outside internal LLVM build/render before reading source or creating output. Missing/invalid values, unsupported optimization and existing literal/public-storage restrictions retain explicit errors. Explicit off is a no-op and preserves existing command compatibility. Public APIs acquire no tick option: SSA public emission emits a block without tick, while Legacy public emission obtains the old default internal text and discards tick. Public ordinary/event/lifecycle paths, C015 private context and C016 public literals remain unchanged.

This naming is honest and the current scope is appropriate. Do not rename it as a guaranteed SLP-only skip, automatic performance mode or audio callback optimization.

## Narrower mechanism tradeoff

Clang's reviewed release [BackendUtil.cpp](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.8/clang/lib/CodeGen/BackendUtil.cpp) transfers its SLP setting into `PipelineTuningOptions::SLPVectorization`. The reviewed [PassBuilderPipelines.cpp](https://raw.githubusercontent.com/llvm/llvm-project/llvmorg-22.1.8/llvm/lib/Passes/PassBuilderPipelines.cpp) adds the SLP pass conditionally, while vector-combine remains a distinct pass. A pipeline-level SLP switch targets SLP more narrowly by kind of transformation but affects functions throughout our shared tick/block/query module. It would change the block control policy and test a different intervention.

A function-selective pass pipeline or separately compiled tick could express a more exact SLP-only question, at the cost of a new pipeline/dependency or artifact composition contract. Neither is needed for this declared attribute experiment. Loop metadata cannot identify SLP work in a straight-line tick. Keep global vectorization changes, frontend pin/cap changes, lanes, AVX2 and KEEL separate unless a retained concrete blocker justifies a fresh slice.

## Falsifiable proof and measurement boundary

Require each full emitted on/off module pair to differ only by the single tick-header token; removing that occurrence must produce byte equality. No descriptor, Plan, literal policy, input shape, body instruction, block/query/public text or default API difference may be normalized away. Exceptional Select-arm transport must be independently specified before execution; transport expectations are raw words, separate from FTZ/DAZ arithmetic controls and Plan differentials.

For selected O0/O3 runtime witnesses, require unchanged complete DLL bytes and complete standard AMD64 COFF bytes after neutralizing only the declared four-byte header timestamp. This compares section contents, unwind material, symbol/auxiliary records, relocations and string tables together, not only `.text` or disassembly. Validate the COFF header and preserve originals before normalization. Selected exact equality is an observed campaign gate, never a universal consequence of the attribute. Any mismatch remains a rejection of this campaign's unchanged-code hypothesis; numerical agreement alone cannot replace this gate.

Keep inherited complete default `.bin`/DLL comparisons and actual helper/import/stack/unwind gates. Tick/block, caller modes, finite typed state and raw exceptional transport still need their declared runtime checks. A descriptor establishes semantic Plan identity; actual object/DLL bindings and checks establish selected executable evidence. Unlinked timing/diagnostic Poly16 objects, including any genuine stack-probe relocation, do not establish module admission and must not be loaded.

The experiment fixes Legacy literals, actual tool hashes/argv and input/output paths, measures the two existing Clang stages separately, declares warm-cache and affinity policy, and includes A/A controls, balanced candidate ordering and a fixed invocation population. The minimum-duration/control/benefit gates must be recomputed from raw retained times for every case/stage, including failures. Separately declared pass reports may support mechanism interpretation; they cannot replace failed timing gates or prove cubic scaling. No favorable extra repetitions or selective source replacement belong in this test.

This source audit establishes no measured compile-time benefit, successful candidate, default adoption, runtime speed, broad numerical/ABI parity, DAW/KEEL behavior, listening, concurrency, hard realtime or cross-platform result. Incoming handoff reports remain separate reported evidence. Root alone performs candidate generation and execution after the source/protocol review.
