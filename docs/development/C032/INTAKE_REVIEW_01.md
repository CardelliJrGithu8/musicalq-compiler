# C032 compiler source and pin intake review 01

2026-10-12. Independent source/data reviewer. Status: **SOURCE_INTAKE_SCOPE_REVIEW_ONLY**. The bounded composition below is appropriate for a fresh qualification. This is not acceptance of a producer/reader protocol, execution result, actual copied source tree, or primary promotion. The reviewer performed Git and source/document reads only; no compiler build, test, tool-version query, project/protocol import, reader, native load, render, or bulk artifact hashing was performed.

## Proposed composition and source findings

Preserved primary parent: `dd45931` on `codex/prepared-block`. Qualified C030 candidate: `7a8cb7257239b1fc1f8d2b70f9c2597ce5b41642`. Root assigns the fresh managed workspace `C:/Users/profe/.codex/worktrees/c32/MusicalQCompiler`, based on the primary parent, rather than modifying or re-entering any closed C027/C028/C029/C030 campaign. Root alone copies/edits compiler sources and executes qualification. This reviewer owns only this primary review document.

Git source comparison establishes that C030 differs from qualified C029 seal `450c3d143118fa75c390b7b0d44a777a82a223ff` only in `Cargo.toml`, `Cargo.lock`, and one `tests/conformance.rs` diagnostic assertion within the source/manifests/tests/examples/toolchain scope. All 21 compiler Rust sources remain identical to C029. Relative to primary `dd45931`, C030 has exactly 28 changed or added source/test/manifest paths:

```text
Cargo.lock
Cargo.toml
src/artifact.rs
src/compact.rs
src/invariants.rs
src/lib.rs
src/llvm.rs
src/module.rs
src/native.rs
src/native_alloc.rs
src/native_public.rs
src/native_tables.rs
src/plan.rs
src/public.rs
src/reference.rs
src/table_audit.rs
tests/allocation.rs
tests/conformance.rs
tests/invariants.rs
tests/llvm_interval_divisions.rs
tests/llvm_literals.rs
tests/llvm_tick_policy.rs
tests/native_tables.rs
tests/public_llvm_literals.rs
tests/public_pointer_lifetimes.rs
tests/table_read.rs
tests/typed_scalar.rs
tests/typed_state.rs
```

The primary checkout lacks both C028/C029 fixture directories. An intake of only those 28 paths is incomplete: the new test sources use `include_str!`, `include_bytes!`, and `#[path]` to consume eight of these files directly. The proposed 38 owned tracked intake paths therefore include all ten unchanged qualified fixture files, retaining the two accompanying provenance/oracle files as well:

```text
docs/development/C028/fixtures/gain.aud
docs/development/C028/fixtures/gain.descriptor.bin
docs/development/C028/fixtures/pulse.aud
docs/development/C028/fixtures/pulse.descriptor.bin
docs/development/C028/fixtures/raw-oracle.json
docs/development/C028/fixtures/receipt.json
docs/development/C029/fixtures/dynamic.aud
docs/development/C029/fixtures/folded.aud
docs/development/C029/fixtures/oracle.json
docs/development/C029/fixtures/oracle.rs
```

The complete qualification input closure is the exact C030 **107-input map**, not merely these 38 edited/added paths. It includes all compiler Rust sources, recursive test/support sources, all source examples, the six Rust examples, manifests/toolchain, invoked `scripts/cooperation_artifacts.py`, embedded fixtures, and the finite historical fixture population. Keep that map's membership exact; the additional C028 `fixtures/receipt.json` is accompanying provenance and needs its own documentary binding rather than a change to the original 107-input membership. All unchanged inputs must match C030; only the two explicit object-request insertions below may differ. No compiler/test/example adaptation or oracle regeneration is proposed.

The actual local Git dependency route must remain `file:///C:/Users/profe/OneDrive/Desktop/Codex%20Projects/MusicalQ/.work/integration` at full revision `019c8cebea9223aa38a3f5fe94eb26be1ba716ff`. Both Cargo manifests and `src/lib.rs::LANGUAGE_REVISION` agree in qualified C030. Source adoption must bind that actual tracked Git dependency and cache membership; a path dependency, different frontend head, or independently reported language branch is not equivalent.

## Explicit C027 addition

**C027 is not inherited by C030.** Git ancestry checking shows `500860040cb5b024bf8b398c2f60394eb16703b5` is not an ancestor of `7a8cb725`; its two `-mno-incremental-linker-compatible` tokens are absent from both C030 and the current primary source. C032 proposes a new composition that explicitly adds the separately qualified C027 mechanism.

The inspected C027 commit adds the token exactly once to the LLVM object-compilation `args.extend` in each of `src/artifact.rs::build_with_interval_divisions` and `src/public.rs::build_with_llvm_options`, immediately before `-c`. The shared `common` argument vectors and separate `-S -emit-llvm` requests remain exact. C032 must make only those same two insertions into its C030 source bytes. Removing each inserted token and its associated separator must recover the complete corresponding C030 file bytes. All other 105 compiler inputs must remain exact. The token must not be moved into the shared argument vector or applied to Native emission, linking, optimized-IR requests, or another compiler invocation.

C027's retained results establish its independently qualified original two-token mechanism, not the current frontend/table composition. The new composition needs fresh evidence; it must not claim a historical C027/C030 rerun or reuse those closed namespaces. Default numerical flags, target features, ABI, backend selection and optimization selections remain exact. Whole-object timestamp determinism in the new composition is an expected result to test, not a pre-existing C032 finding.

## Functionality boundaries

The source changes admit bounded immutable resources, signed I32 reference reads and complete v4 semantic identity. Table-backed machine emission is reachable only through the explicit internal nonallocated `artifact::build_table_native` factory. Ordinary CLI/default/internal/public/allocated/LLVM table-bearing emission still refuses, including unused or folded declarations. Empty-resource factory requests delegate the existing Native O3 build. No ordinary CLI route is changed to select the table factory.

The reviewed changes preserve the table-free default path, exact expression order, per-frame/event behavior, persistent state, complete caller FP restoration and existing output ownership rules. The new Plan `tables` field requires the copied manual-Plan fixture adaptations already qualified in C030; external consumers constructing a Plan literal must account for that source API addition. Table resources remain separate from mutable instance storage. Resource naming does not enter the internal executable identity, while complete declaration-order raw content and unused/folded resources do; that is the previously accepted T001/C028 contract.

C031 public-table composition, V001 frontend API/completion implementation, S001 resolver adoption, Claude CL05/CL06 and D027/D028, new backend families, performance, DAW/listening, installation and release are outside this intake. No V001 pin/API move or C031 implementation is included. No default or unsupported-family regression requiring an additional source change was identified in this bounded proposal.

## Required fresh gates before primary adoption

1. Freeze and independently review the actual composed 107-input map, complete include/source closure, exact 38-path intake whitelist and inverse-token equality. Preserve primary source backups, all preceding source/evidence seals, and physical sibling handoff bytes. Do not merge or cherry-pick the C030 tree wholesale: it contains historical evidence additions and lacks current primary V001/C031 documents.
2. Preflight the exact 13 historical C015/C016 fixture files and three intentionally absent DLL paths from C030's `HISTORICAL_FIXTURES.json`. Retained primary history may be consumed only at matching bytes. Provision missing historical inputs from qualified retained bytes with provenance; refuse conflicting existing bytes and do not regenerate or overwrite history.
3. Use a fresh target/Cargo-home/artifact namespace with short roots. The assigned `c32` workspace permits `artifacts/1`, exact numbered per-suite `t/00` through `t/24`, and `temp/00` through `temp/24`. Bind each suite's `MUSICALQ_TEST_ARTIFACT_ROOT` and TEMP/TMP. A short target directory alone does not address the known generated-history path failure. Actual generated-path bounds, finite output families and strict path admission require review in the new protocol.
4. Build all **32 compiler targets** once with `--all-targets --no-run`; admit all **33 executable artifacts** and exact metadata/source/role identities. Execute the **25 populated suites and 154 exact cases** once, serially, with zero failed/ignored/measured/filtered counters. The six unchanged Rust examples and zero-case audioc harness remain compile-only; the ordinary audioc companion may be used by inherited CLI tests. This does not qualify frontend-owned suites, doctests or benchmark mains.
5. Compare the exact **24 C029 Native output controls** byte-for-byte against their frozen qualified counterparts after the unchanged native_tables suite. These are the predeclared stable output files, not an assertion that every generated log/map/path-dependent sidecar has identical bytes. Preserve exact signed boundary, raw resource, address, lifecycle, FP and refusal expectations.
6. Independently check the proposed Gain CLI Native/LLVM O0/O3 render controls against a predeclared exact dyadic WAV oracle. Separately build repeated internal and public LLVM object controls through the declared CLI/API routes, with their original numerical/target settings, and require complete object equality plus raw COFF timestamp zero. Inspect actual commands to prove the token applies only to object requests; optimized IR must retain the original request flags. Freeze the precise workload/options/repetition count and artifact comparisons before execution.
7. Review the actual producer and retained reader source before execution, then independently review the resulting retained data and concrete publication documents. Preserve every genuine failure with its source/declaration/streams and use a new explicitly reviewed correction scope/location when required; no unchanged favorable rerun. Existing C030 qualification is a dependency, not the fresh C032 result. No primary source/pin adoption is accepted until the new composition's required gates pass.

This document accepts the suitability of the bounded intake proposal only. It supplies no protocol-source acceptance, execution pass, performance claim, or permission to alter sibling work.
