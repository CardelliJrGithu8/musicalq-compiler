# C099 corrected allocation fixture and remaining CLI validation

Status: IMPLEMENTATION_CONTRACT_NOT_QUALIFICATION

This is a selective successor to the closed C098 failed test phase, checkpoint `f2022bc578a6b915cc285dd343ae515064c4c293`. Its original 65 files /2,656,490 bytes remain immutable under CLOSED SHA `05a1ff79ce93d53b7490874aa75cb5316dcdbe04bc5c14ff2160fa050f2db012`. C098 remains build-passed/test-failed. Actual-data review `5e5e04ced31b59326627c5145c00d2316c33a0a05eee5b404f338be6d304165c` and the separate literal review `c6ff2da729228d2eb8c7a11d6c66fa07847412cb825d5650eefa705633562c70` admit only the specified retained passing/partial results.

## Correction and source epoch

BEFORE_SOURCE SHA `395d4dc26afa455f98ee97f4d77341b93c575f559cd39e7947768883c3ad53c5` records passing complete C098 source/resource/seal checks before the edit. Its single candidate alias preserves `src/processing_tests.rs`, original SHA `e3e20b4e1963f30db918b2e858f9ad90da824c416e9fd2a0c2efd2441376e088`. Corrected SHA is `fe10f1515db05f415754afea92111a15e2cfcca066b40ea6fa320df0fa7947ea`. Current source namespaces remain 14/16/31/62. All 1,062 predecessor source expectations remain covered through the alias join; every other bound file stays unchanged, and the intentionally edited logical path resolves through its exact preserved original.

Root's correction adds a private event-function replacement helper and changes only the CONTEXT_COUNT/BLOCK_ALIGNMENT callsites. Assert one exact event definition, one operand within it, a changed result and byte-exact outside prefix/suffix. An inverse of only that helper and two callsites must reproduce E3 exactly. The other six methods, production compiler sources, generated-IR routines, dependencies and CLI code are unchanged. No old source guard may run against the corrected path. Normal authenticated predecessor admission/resources and pure report/CLI helpers may be composed without changing globals.

## Actual commands and evidence joins

Independently review a new explicit direct-rustc lib-test command before execution. Use the held compiler/linker, explicit inherited target/no-vectorize flags, exact admitted C098 frontend rlib and dependency search path, required CARGO_MANIFEST_DIR and frozen environment. This is a reconstructed command, not an observed replay of Cargo's internal argv or an independent all-target rebuild. Compile all required test definitions once into a fresh bounded pool; do not execute unselected methods.

Run only `processing::tests::actual_allocations_must_match_the_certified_private_shape` by exact test filter. Require one passed method, four actual unknown-control reports and their specific allocation causes. CONTEXT_COUNT and BLOCK_ALIGNMENT add two new distinct controls. DYNAMIC_ALLOCA and EXTRA_FIXED_ALLOCA repeat the two already completed partial controls within the changed method; retain and charge both observations. C098's failed method never becomes a passing old method.

Join the independently retained three integration methods, six other private methods, four canonical positive reports, three request violations, 23 prior distinct negative controls and acyclic-helper positive with the corrected-method result. The completed join must account for 27 negative-control observations across attempts and 25 distinct controls, with 3 violation /22 unknown distinct outcomes. Retain the selected source-effect scope and explicitly false machine/image/runtime/physical-stack/WCET guarantees.

Execute the 13 previously unrun CLI cases through the unchanged reviewed C098 helper with the actual inherited context and new launch/record root: three retained/default/explicit dependency comparisons, four canonical processing positives, three request violations, two argument refusals and one unsupported-completion setup refusal. Use the exact held C098 normal CLI and C097 legacy CLI; do not rebuild them. Validate actual stream/exit placement and JSON as declared in C098. Fresh harmless-process controls remain zero; reuse the accepted helper/control evidence.

## Gates and limits

Build and test phases each need an accepted exact source freeze, all predecessor aliases/closures/seals and tools/configurations, fresh actual usage/reset/time within300 seconds, current resource checks and bounded Job cleanup. The pools are256 MiB build/64 MiB output/64 MiB temporary, adding402,653,184 bytes; required C is102,750,590,909 bytes, D4 GiB. All old holds, Git growth cap, RAM/commit requirements and64 GiB contingency remain. No percentage floor applies. Polled disk/file limits remain observations; the held Job helper separately enforces process/memory controls.

Preserve every invocation, stream, result, failure, receipt and postcheck. No unchanged producing retry, completed old model replay, all-target rebuild, emitted-DSP object generation/link/loading, host/audio or performance run belongs to C099. Freeze the runner and exact compile command, then admit them independently before execution. Test-method success, retained case acceptance and aggregate qualification remain distinct records.
