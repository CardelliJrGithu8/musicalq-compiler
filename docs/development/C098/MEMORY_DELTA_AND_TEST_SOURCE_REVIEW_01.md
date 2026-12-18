# C098 memory delta, CLI and test source review

Status: C098_MEMORY_DELTA_AND_TEST_SOURCE_ACCEPTED

This accepts only the root-authored memory-limit delta, the CLI routing/help changes, and the Native-authored test sections identified below. No unresolved finding remains in that scope. It is source review, not a build, test result, complete core certification or execution admission.

## Identities and authorship

| Role | Bytes | SHA-256 |
| --- | ---: | --- |
| Preserved original core, `artifacts/development-C098/source-review-before/processing_core_01.rs` | 39,741 | `5ce9d8adb1185a8aa22ae1fb621103d9acc7c30e56e1627e74beeac897ab6c1e` |
| Root memory-delta core, preserved as `artifacts/development-C098/source-review-before/processing_core_02.rs` | 39,879 | `66c24b1d902563180903b82c06f1fa1f4b0b27da20e1363a358107d944fbe137` |
| Current combined `src/processing.rs` | 41,394 | `8db56e5917e07240f27882e7a157d56cf9fbd2c516518403bbd07cab5fbb5f9e` |
| Native CLI before the root help clarification, `artifacts/development-C098/source-review-before/main_01.rs` | 14,176 | `b19019321674f9f86fe7bf534fb34312f26b3e1b12c474dad464edbd54a620d9` |
| Current `src/main.rs` | 14,249 | `0a92c7d00416af0ef75ff88c7a4f2b5fc6a6459e2f36b23eec36655ea94d44ec` |
| Unit tests before the delegated CFG repair, preserved as `artifacts/development-C098/source-review-before/processing_tests_02.rs` | 8,584 | `b4b8e5af8b5dec6fd7b31c6490b650b50edd12db951e1103c1866b4890e23820` |
| Current `src/processing_tests.rs` | 9,875 | `e3e20b4e1963f30db918b2e858f9ad90da824c416e9fd2a0c2efd2441376e088` |
| `tests/c098_processing.rs` | 5,314 | `6a1d41630e2cc718d0fc1226cfab9dbf9b12c1cb0e57eba8e3a65044bb53b3bb` |
| `docs/development/C098/CONTRACT_01.md` | 9,668 | `c518df97ad045421698664e10d221b317336520eeddbf6fc0d76e8d148a797a7` |

Machine authored the original processing core and subsequently authored the delegated helper-CFG repair and its new unit method. Those are not independently certified by this review. Root owns their independent core review. Machine did not author the Native CLI, its original six private test methods, or the three integration methods. Root authored the symbol/effect memory limits, the symbol-limit control and the final help clarification; those deltas were independently inspected here. Current combined hashes identify composition, rather than expanding this review's independence.

The original strict-FP test candidate remains separately preserved at `artifacts/development-C098/source-review-before/processing_tests_01.rs`, SHA-256 `29d3fa6455bd1cf909a044805d7f8e6cd6464b000b8d4e755e3789b944c0b831`. The later unit candidate corrects declarations, inserted calls and new helper definitions to retain the required `strictfp` context. No old frozen source or evidence was changed by this review.

## Memory delta

The exact original-to-root-core diff adds `MAX_SYMBOL_BYTES = 128`, reduces `MAX_EFFECTS` from 65,536 to 16,384, applies the name cap to recognized definition/declaration/direct-callee names, exposes `limits.symbol_bytes`, and clarifies unsupported-name diagnostics. Other core behavior is outside this narrow delta review. Names rejected by `name()` are not cloned into retained call chains. Unsupported definitions, declarations and calls produce Unknown rather than admission.

For the identified provenance multiplier, the retained effect-chain symbol payload is bounded by `16,384 * 32 * 128 = 67,108,864` bytes. Call edges can include the next callee before the depth refusal, so their corresponding bound is `4,096 * 33 * 128 = 17,301,504` bytes. Inspected functions are visited once; copied effect instruction details come from the bounded 2 MiB module. Containers, string headers, JSON construction and other analysis inputs add overhead. This is a structural estimate for the repaired multiplier, not measured RSS, a formal global allocator proof, or a replacement for the separate 4 GiB Job memory limit.

The module/line/function/graph bounds remain explicit, and Unknown blocks `admitted()`. The symbol-limit control supplies an otherwise recognizable unused function whose name exceeds the new cap, while staying below the existing line/module limits. The JSON format source contains the corresponding extra placeholder and argument; a primitive neutral-value parse confirmed the template's field structure without calling the serializer or analyzer.

## CLI review and resolved wording finding

The source diff against the preserved C097 `main.rs` keeps the existing dependency-analysis call and output route. With the new options absent, it still lowers through the legacy compile path and prints `invariants::analyze(...).json()`. Explicit `--analysis dependencies` selects that same route. This is a source compatibility finding; actual output compatibility remains a validation obligation.

The new options are restricted to `analyze`; frame/event options additionally require processing mode. Existing argument, I/O, frontend and setup failures retain the human error route. Processing obtains the actual Program through the pinned frontend, invokes the Program-only facade, prints a permitted report once to stdout, and returns a non-admitted report through `CliError::Processing` for one stderr line and exit 1. It neither routes a processing report through the human error prefix nor enters the object builder/render path. The existing check JSON route and legacy error formatting remain distinct.

The initial generic help statement that no code was emitted could be read as applying to the new processing mode. Root preserved the previous CLI and resolved this finding by qualifying the no-code statement to dependency analysis, and stating that processing generates LLVM text in memory while running no object compiler or generated code. The current CLI hash above binds that two-line wording delta.

## Native test source

The reviewed original six private methods use the private changed-module seam and actual emitted private-body boundary. They cover direct and transitive allocator violations, declared/unresolved and indirect calls, unknown asm, dynamic and extra fixed allocation, context-count/alignment changes, event/cursor/frame anchors, malformed/duplicate definitions, unknown/atomic instructions, call recursion, violation-over-unknown dominance, and byte/line/function/graph/symbol limits. Selectors assert their unique expected source occurrence before replacement. Diagnostics and static call chains are checked where needed to distinguish the intended causal source. The strict-FP repairs preserve the expected call/declaration/helper attribute forms; these textual controls do not constitute independent LLVM verifier or machine validation.

The three integration methods cover the exact Incoming, Computed, Latched and Dyadic fixtures; equality of returned module text with the existing facade; actual Plan descriptor and layout/event bookkeeping; public 4096/4096 request limits; valid zero/zero requests; definite request violations; and truthful None/over-frame setup refusals. The three simple C035 cases must not claim unused constrained-intrinsic declarations as effects; Dyadic supplies actual constrained arithmetic edges. The over-frame case retains a verified Program and compares the analyzer refusal with the existing facade's refusal.

These tests are library-only source. They contain no child process launch, object compiler, generated-code load, host/DSP execution or artifact-writing protocol. Their eventual execution will invoke the frontend and in-memory emitter. This review did not invoke either one.

## Delegated repair excluded from independent acceptance

During root's full core review, a reached newly defined helper could have an uncontracted CFG loop despite an acyclic call graph. The current combined source adds a Kahn/DAG check over its parsed branch targets for helpers other than the two versioned generator functions. The new seventh private method supplies a branching acyclic helper positive and a reached self-loop negative requiring the specific `uncontracted helper CFG cycle` cause. Machine authored that repair and method after explicit delegation; root must independently review them. This document does not certify its own repair.

Current source inventories predict seven private methods and three integration methods, 25 named negative controls (three Violation and 22 Unknown), plus the explicit acyclic-helper positive. The preceding reviewed private snapshot had six methods and 24 controls. These are source counts, not executed outcomes. Any runner/freeze must use the final inventories rather than the earlier counts.

## Limits

Only source/plain-byte/hash/diff and neutral JSON-template inspection were performed. No project function, preparation helper, guard, compiler, test, optimizer, model, object tool, Git command, host or emitted DSP was executed. The runner was not complete at this review boundary; this acceptance supplies neither runner admission nor readiness to execute. Physical stack, machine/image qualification, runtime permission and optimizer application/refusal reports remain unestablished by the processing analysis and this review.
