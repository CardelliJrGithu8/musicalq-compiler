# C104 independent emission harness source review

Status: C104_HARNESS_SOURCE_ACCEPTED

internal_llvm_emission_01.rs SHA256: c5c5097e75a980a11721debacdd6d920a8c6e00579fb17bed5f34e0b2705e2bb

PROPOSAL_01.md SHA256: 8dc18e18f36f671b2dcb716fed6345ef4cb2af954a6061baccb81a89e84962c9

Root independently read the complete Link-authored 9,582-byte harness and 8,613-byte proposal, together with the actual artifact.rs default LLVM branch, llvm::emit/default-options routing and module identity/descriptor/query APIs. No actionable source finding remains. This accepts the component only, before a runner, source freeze or producing command is admitted.

The unchanged source is embedded through the one explicit include dependency. The no-argument harness performs one frontend compile and one Plan lowering, then records actual observations and joins. It calls each existing descriptor, default LLVM emitter, query generator and Plan dump entry once. Explicit-entry counters do not relabel internal verification work. The combined LLVM unit is the existing kernel string plus the existing query string with no intervening normalization, matching the production artifact construction. Legacy literals, false tick-noimplicitfloat and Legacy interval divisions remain the default; no experimental division policy or numerical change is adopted.

Output ownership is explicit: the exact compile-time manifest directory plus the fixed emission suffix, an exclusively created initially absent directory, and create-new writes for three payloads and the report. Each file is bounded before creation, flushed and extent-checked. A partial payload or report remains preserved on failure. If report publication fails, stdout changes to a failed status while the original partial report is retained; a caller must reject that outcome. The successful stdout/report equality, exact physical namespace and hashes still require later independent observation.

Program/Plan summaries and raw vectors are actual values, not embedded C102 expected data. The observer reports joins rather than asserting its own correctness. Existing checked Plan/descriptor operations precede LLVM serialization. The later comparator must check the frozen package, type/count/commit coherence, all join flags and the descriptor/query byte binding. Historical node/context counts are not a golden. Intended mq_tick_v1/mq_process_v1/mq_query_v1 names are not claimed as observed binary exports.

No artifact::build, Command, external tool, library rebuild, reference evaluator, model, loader, host, DSP or benchmark path exists. Object/image produced and artifact/runtime authority remain false. The library and tools, exact build environment including CARGO_MANIFEST_DIR, include dependency, outputs, stream/resource bounds and separate phase freshness must be frozen and reviewed before execution. Actual LLVM text emission, object construction, machine/image admission, audio correctness and performance retain their separate evidence boundaries.
