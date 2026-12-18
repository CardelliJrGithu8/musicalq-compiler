# C103 actual Program and Plan admission

Status: C103_SOURCE_PROPOSAL_ONLY

This proposal advances the [C102 metadata package](../C102/WORKLOAD_01.json) to one actual source/Program/Plan inspection. It adds a standalone diagnostic executable, not a production compiler API or CLI change. This proposal and its [harness](program_plan_inspection_01.rs) have not been compiled or executed. A separately reviewed runner, complete source/input freeze, actual C102 closed-root authority and fresh usage/resource observations are required before producing work.

## Scope and existing APIs

The harness embeds unchanged [examples/math_voice.aud](../../../examples/math_voice.aud) with `include_str!`, requests `Some("MathVoice")`, calls the retained `musicalqlang::compile` once and lowers that same Program through retained `musicalqcompiler::plan::Plan::lower` once. These are the existing public APIs used by `src/lib.rs:30-32`. Lowering performs the normal Program/voice/completion admission; it is not replaced by a custom verifier. The frontend compiler's existing 16 MiB worker thread remains its implementation, not a new child-process protocol.

Program's public slots expose actual names, owners, types and initial words. Its public voice groups expose actual note/shared indices and state membership. Plan's public vectors and methods expose actual raw initial words, persistent types, input/table/completion facts, ordered writes and logical context size. Existing CLI `inspect` only prints `Plan::dump`; it omits names and initial vectors, so it is insufficient for this package. There is no need to rebuild or modify the CLI or compiler library.

The harness emits one JSON record of actual observations. It contains no C102 manifest, expected slot list, expected initial vectors, expected node count or historical Plan-size oracle. The independent future runner compares its output with the frozen manifest and source-derived membership/commit expectations. A `REPORTED` status means serialization completed, not independent admission. The [contract](CONTRACT_01.md) defines the comparison and failure boundaries.

## Reused identities

| Input | SHA256 / identity |
| --- | --- |
| `examples/math_voice.aud`, 692 bytes | `a1a77b9665672885d09b80c7988eeab53909bb58e4e8845809c7443b9d74d448` |
| C102 `WORKLOAD_01.json` | `d769e7adfefa9591527a1efb9af4b0e4242a01d75c8ef138177bc1d5d2c3fd05` |
| Retained C101 `artifacts/build-C101-01/libmusicalqcompiler.rlib`, 49,695,368 bytes | `a3596a945cbbb6b4e793b896ad1eab9dc665fc6a84a27993a34184164baf3c98` |
| Retained frontend `artifacts/build-C098-01/debug/deps/libmusicalqlang-5e97850df4775a51.rlib`, 40,946,510 bytes | `ce560e4885e66b84512739c0b0bb5a588cb931ee37b26c7b0e108b437003353d` |
| Frontend revision / compiler `LANGUAGE_REVISION` | `55551872c837bba9b8aef4390ea86ed459f607aa` |
| Held Rust 1.90.0 `rustc.exe` | `1a9f8c489a90009ce5db828d0a7436a1354789c42590d73ff5cc8b4e53695612` |
| Held MSVC 14.44.35207 x64 `link.exe` | `ca11e6c45debd34bf652dfe984c5360a531a005ed78bf72852330c9c2590cf0d` |

The retained libraries must join the accepted C101 build receipt and clean postcheck, their physical hashes and inherited source identities. A similar filename or the public language revision alone is insufficient. C102's exact five-file package and all historical failure/repair evidence remain immutable. Its closed marker must be published and authenticated before the new producing attempt; this proposal does not invent or predict that marker.

## Two-command validation plan

1. Compile only `program_plan_inspection_01.rs` into a fresh C103 build pool with held Rust/MSVC tools and both exact retained rlibs. Use the C101 standalone-harness recipe: edition2021, link output, debug information, opt-level0, debug assertions, overflow checks, explicit `panic=unwind`, x86-64 baseline, loop/SLP vectorization disabled, explicit linker, held B98 dependency search path and a fresh C103 metadata/output name. Pin the final full argv/environment before launch. Cargo, library rebuilds, frontend rebuilds, test harnesses and old binary replay are outside this plan.
2. After a clean bound build receipt/postcheck and a separate fresh admission, execute that one newly compiled inspector with no arguments. Preserve raw stdout/stderr and command/cleanup evidence before JSON assertions. Independently compare the resulting actual Program/Plan record with the frozen C102 source package and source-derived membership rules. No source argument parsing or manifest ingestion occurs inside the inspector.

These are two new primary commands: one Rust harness build and one inspection. Rust's build may normally launch the admitted linker; that is covered by bounded Job containment, not counted as a source inspection or DSP execution. Existing transports and source/resource/usage mechanisms should be composed normally by the later runner, without changing old globals or replaying unrelated campaigns.

## Bounds and evidence limits

Reserve 64 MiB new build, 16 MiB shared new output/source/metadata/captures and 16 MiB new temporary space: 100,663,296 bytes additional. Retain every prior pool, including C102's 1 MiB metadata reserve. C102's required-C value 103,154,292,669 therefore becomes proposed C103 required-C 103,254,955,965; D remains at least 4 GiB and inherited RAM/commit/Job/Git limits remain in force. No account-percentage floor is introduced. Exact deadline, source closure and file inventory are later runner admission obligations; existing qualified 180-second primary/5-second cleanup and 2 MiB combined stdout/stderr bound suffice as the proposed outer ceiling, not timing evidence. A completed inspection report must fit 1 MiB before parsing.

Success admits this exact source's observed Program/Plan metadata against this exact package. It does not emit IR, encode a descriptor, emit/link/load a DSP artifact, evaluate a reference tick, create a host instance, process audio, measure performance, certify machine frames or add runtime profiles/Legacy18 cells. Logical `context_words` is an observed Plan allocation fact, not a native stack/unwind or helper bound. Numerical policy is unchanged, and no explicit frontend folding/optimization pass is adopted. Later correctness and matched profiling remain separate reviewed slices.
