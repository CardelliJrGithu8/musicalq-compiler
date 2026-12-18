# Versioned scalar numerical policy

Status: POLICY_VERSION_1

`audioc numerical-policy` prints the current policy as deterministic JSON. It accepts no source or options. The library exposes the same description through `numerics::policy().json()`, with `policy_id()`, `policy_version()`, `schema_version()` and `fp_mode()` getters. These functions describe the supported compiler contract; they do not inspect the current CPU, floating-point environment, installed tools or an executable artifact.

The schema is `musicalqcompiler.numerical-policy`, version1. Policy `musicalq.scalar.windows-x64-sse2`, version1, describes the verified scalar Plan, compiler-owned internal kernels and guarded reference evaluator for `x86_64-pc-windows-msvc` with SSE2. The pinned language revision is included as a separate field. A schema change and a numerical-policy change have separate version numbers.

## Arithmetic and transport

The existing processing/reference FP window installs MXCSR0x9fc0: nearest-even rounding, masked exceptions and enabled FTZ/DAZ. Normal returns restore the complete caller MXCSR, including its prior sticky flags. Hardware-fault recovery, foreign code and every public-host ownership/lifecycle condition remain outside this statement. The report introduces no reassociation, FMA contraction, reciprocal approximation or relaxed mode.

F32 arithmetic uses binary32. The existing comparison contract requires exact non-NaN output/state words or both results being NaN; that equivalence does not promise a canonical arithmetic NaN payload. Transport preserves the selected raw word, including signed zeros, subnormals and NaN payloads. Negation flips the sign bit; eager selection evaluates Plan operands and transports the selected word. State defaults and commits use raw typed words. Bool storage is canonical0/1 under the verified Plan/storage preconditions.

I32 negation/add/subtract/multiply wrap modulo2^32, ordering is signed, and runtime conversion to F32 is signed nearest-even inside the FP window. Float equality/order predicates are ordered, inequality also recognizes unordered operands, and arithmetic comparisons apply DAZ to subnormal operands. No integer division/remainder, shifts, general bitwise operations or Bool numeric conversion is added.

These statements describe the existing source and selected qualifications documented in [ARCHITECTURE.md](../ARCHITECTURE.md). Reading a policy report supplies no new all-Program numerical proof, generated-DSP execution, target/OS detection, callback-time, DAW or production-host qualification. Existing optimizer/backend behavior retains its own admission obligations.

## Compile-time boundary

[C100](development/C100/RESULTS_01.md) separates ordinary source compilation/Plan initializer transport from direct dependency folding. The selected36 ordinary source boundaries and36 guarded reference ticks agree with manual nearest-even words and preserve the caller word. Each separately invoked direct frontend folder has8 directed-word differences and25 precision-flag changes in its36 selected observations. Those counterexamples remain preserved.

The report therefore identifies the direct frontend folding APIs as outside this qualified compiler boundary and records that an explicit frontend folding pass is not adopted. This refers to the pinned frontend's direct fold_node/fold_constants entrypoints, rather than denying LLVM's existing backend optimizations or every internal frontend semantic calculation. Future compiler-owned folding needs separate caller-mode, flags and transport qualification. The frontend worker's own mode/inheritance remains unobserved. The report changes neither the dependency nor working runtime semantics.

## Identity and CLI behavior

A policy ID/version names this description. It is separate from the Plan/layout descriptor, artifact certificate, executable hash and full cache key. The report adds no fields to existing Plan/layout identities or ABIs. Rebuilt compiler/CLI binaries have their own hashes. Future compiled-artifact reuse must bind all relevant source/dependency/toolchain/target/numerical/ABI/pass identities and content integrity separately.

Success writes exactly the library JSON plus one newline to stdout, with empty stderr and exit0. Any extra argument is rejected before source access with empty stdout, the existing human error convention and exit1. Help adds one line describing this command. Existing check/inspect/analyze/build/render parsing and formats retain their established paths.

The implementation is [numerics.rs](../src/numerics.rs). The [C101 proposal](development/C101/PROPOSAL_01.md) defines the selected slice; actual qualification and exact evidence are recorded separately in [the roadmap](../ROADMAP.md) and its C101 results. A report describes the policy independently of its caller's artifact or target qualification.
