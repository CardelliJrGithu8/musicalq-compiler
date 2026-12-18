# C101 actual policy and CLI data review

Status: C101_ACTUAL_POLICY_DATA_ACCEPTED

Findings: none within retained report/schema/getter/caller-state/CLI compatibility and build-artifact joins. The six metadata observations and six CLI cases match the frozen contract. This is evidence that the reporting interface works at the selected scope, not new arithmetic, backend, host or runtime qualification.

The reviewer authored numerical_policy_checks_01.rs, POLICY_EXPECTED_01.json, the proposal and contract, and previously authored C100's harness/processing core. Root independently reviewed this harness and Golden and separately compares the actual literal bytes/process evidence; this report does not independently self-certify the reviewer's implementation/oracle. The policy implementation and runner are other authors' work. Review used only stdlib JSON/bytes/hash/source inspection; no project function/import, guard, compiler, CLI, harness, model, emitter, host or binary was executed or replayed.

## Actual library/schema observations

The14,104-byte raw harness stdout has exactly six policy-observation rows followed by the required summary. All actual JSON was parsed with duplicate-member/nonfinite-token refusal. Every observation has the exact22-key schema; integer/bool/string types match, including rejecting bool-as-int equivalence. Each actual report_json STRING decodes to the exact fourteen-field policy object and equals the1,643 Golden bytes before its final LF. This checks captured report strings, not only an echoed pass status.

| Requested caller MXCSR | Captured before | Captured after | Captured outer before/after |
| --- | --- | --- | --- |
| 0x1f80 | 0x1f80 | 0x1f80 | 0x1f80 /0x1f80 |
| 0x9fc0 | 0x9fc0 | 0x9fc0 | 0x1f80 /0x1f80 |
| 0x3f80 | 0x3f80 | 0x3f80 | 0x1f80 /0x1f80 |
| 0x5f80 | 0x5f80 | 0x5f80 | 0x1f80 /0x1f80 |
| 0x7f80 | 0x7f80 | 0x7f80 | 0x1f80 /0x1f80 |
| 0x9fe5 | 0x9fe5 | 0x9fe5 | 0x1f80 /0x1f80 |

All getters/report fields agree on policy ID musicalq.scalar.windows-x64-sse2, policy version1, schema version1, FP_MODE40896/0x9fc0 and language pin55551872c837bba9b8aef4390ea86ed459f607aa. Both precise direct-frontend fold fields are false, and changes_plan_or_layout_identity_bytes:false refers only to Plan/layout bytes, not unchanged new executable hashes. Target description/probe, report/certificate/cache and runtime evidence booleans match the independently frozen object.

The actual summary is C101_POLICY_LIBRARY_PASS: observations6/expected6, policy_calls_started6, report_reads_completed6, failed_observations0, failures0 and panic_observations0. All source_compiles/plan_lowers/model_calls/generated_DSP_executions counters are0 and runtime_qualification false. Harness stderr is empty. The exact raw observations in the receipt equal those parsed from stdout. Caller preservation here concerns the metadata report path only; it is not a new numeric-operation matrix or worker-inheritance observation.

## Actual six CLI cases

| Case | Exit | Stdout bytes | Stderr bytes | Comparison |
| --- | ---: | ---: | ---: | --- |
| numerical-policy | 0 | 1,644 | 0 | exact Golden including one LF and strict parsed object |
| nonexistent source-looking operand | 1 | 0 | 53 | exact pre-source argument refusal |
| --backend native | 1 | 0 | 53 | same refusal |
| --unknown | 1 | 0 | 53 | same refusal |
| help | 0 | 2,742 | 0 | eight exact old source literal outputs plus one new line |
| default dependencies | 0 | 1,413 | 0 | exact retained actual C099 command/streams |

Each refusal stderr is exactly `error: numerical-policy accepts no source or options\n`, with one LF. The source-looking operand remains absent, and the reviewed early branch supplies the source-before-IO causal boundary. All actual argv arrays match the frozen six-case plan and exact new CLI artifact.

Help was independently reconstructed from the fixed before-main static println literals, then checked against current source order, the one predeclared new literal, input expected bytes and actual stdout. No actual old-help stdout baseline or old binary run is claimed. The eight original literals remain unchanged. This intentionally extends help rather than claiming complete historical help equality.

Default dependency stdout/stderr/exit and argv after the executable match the actual retained C099 dependencies-default invocation/result/streams. The immutable computed.aud argument/cwd binding matches. Old binary execution is not used. The source-derived help baseline and actual dependency capture retain their different evidence types.

## Build and actual record joins

Three compile invocation argv arrays equal the frozen commands. The exact new library SHA is recorded before/after both dependent builds, and the held frontend role matches. All five build files independently match the build receipt's hashes/sizes:49,695,368-byte rlib,3,084,288-byte CLI,212,480-byte harness and two PDBs. Total93,673,608 bytes is below128MiB. Library stderr retains5,582 bytes with18 dead-code warnings and no compiler error; CLI/harness build stdout/stderr are empty. No frontend or all-target/examples rebuild is claimed.

Both phase receipts and clean postchecks bind the actual freeze/intake/runner; the test receipt binds the exact clean build postcheck and receipt. Actual executable roles used by harness/CLI invocation records match the built artifacts. Ten result records are present: three builds plus seven test-phase commands. All match declared exit0 except the three expected exit1 refusals; no process error, timeout, overflow, handle-close or cleanup error appears. Root's independent process/resource/freshness/source review supplies the full containment-gate authority; no process replay was needed here.

There are20 raw stdout/stderr files totaling25,644 bytes. The canonical compact sorted map relative to A101, with each row {sha256,bytes}, hashes to8aceaae18f0060b832ef57cdbe5ae2a825951b618c1957f1a22dce4f93352153. Every receipt-referenced result/raw binding checked physically.

## Principal bindings

| Record | Bytes | SHA256 |
| --- | ---: | --- |
| Source freeze | 538,082 | `5c684aeb4e8b9c46126b62159c183d92cea728ef4ee8014a515d4c0fc72472e1` |
| Integrated source review | 2,908 | `dfb95abfbee96b14ec73ff8ee8c7ffdfc9e03efcad464a3089b10302103f6f0e` |
| Inputs | 374,529 | `e816138cd8f3320a702d2fef3c15caa158771625e7aa907f0f6e32ad2ecc16b7` |
| Golden JSON | 1,644 | `612dcba26cf922f951a773bda5071dfda04109a42baeb2b7fb3264a5eb0c33d6` |
| Standalone harness source | 5,672 | `3493f1f8638171a173dcf4edf5bba000a0b1b69c26877ac655e1bd49dd68486e` |
| Scientific/API contract | 9,464 | `1a8d3afe2415541fdc824bc8baea1f7c1e62c345bb228ed4ab882fd983399aeb` |
| Build receipt | 9,021 | `935f7eb1fe3c7413ec5b0dd74b3bd6abe4a28fe1b0a6f2278846877677859dc5` |
| Build postcheck | 73,670 | `1caf967669d669c083abf95780f6c6d38f93514f67581b11f89e46a0fa5c31ac` |
| Test receipt | 24,212 | `6ad83912023a06d0e9fa0dfa3e9296acc0d7989b2488ac7d2a1f800bae014d84` |
| Test postcheck | 73,670 | `ea9f574bcd5bb0781584236060bad105376712efd866a7a82610f155a0268aec` |

| Raw evidence | Bytes | SHA256 |
| --- | ---: | --- |
| test/harness.stdout | 14,104 | `db924cdbc6e0dfafcea7c968b065eed81505ee845b6aff29f162d781caacfb53` |
| test/policy.stdout | 1,644 | `612dcba26cf922f951a773bda5071dfda04109a42baeb2b7fb3264a5eb0c33d6` |
| test/source-refusal.stderr | 53 | `d0ebb2ad7839905b64941e0f2db9ce2d7fb481b7486b792dd40135c79593f180` |
| test/backend-refusal.stderr | 53 | `d0ebb2ad7839905b64941e0f2db9ce2d7fb481b7486b792dd40135c79593f180` |
| test/unknown-refusal.stderr | 53 | `d0ebb2ad7839905b64941e0f2db9ce2d7fb481b7486b792dd40135c79593f180` |
| test/help.stdout | 2,742 | `062d73fb5933daefd1176e27eb15f283b8cb70277daa6f82b29acb20dd4d7ae5` |
| test/dependencies-default.stdout | 1,413 | `f5bde521e0509e5341e8d0b95791bff9c0f434ac8cc98cb757e94b1d86e42497` |
| build/library.stderr | 5,582 | `65f2b66c0936209ab6711b27da1b16995fb4a45ad8e371a57b85a348e7370dc2` |

| Build artifact | Bytes | SHA256 |
| --- | ---: | --- |
| audioc.exe | 3,084,288 | `a1606b05b15272ffb2d2aabe6defd2adc1f62746a2a5b937e920a3a17605e207` |
| audioc.pdb | 24,858,624 | `8a213a4f6e158012c798802eecaefdbcd75952abf89cd8338a319f208e81bd31` |
| c101_numerical_policy_checks.exe | 212,480 | `17b0fc30bc42b7a12d2a85c864e3c192aed27d7fe82b6ef288a1a57c924ee094` |
| c101_numerical_policy_checks.pdb | 15,822,848 | `486aea004913d23322855903be29b93c85a8fef4b9408d2c0bdbc0cf50ec27c9` |
| libmusicalqcompiler.rlib | 49,695,368 | `a3596a945cbbb6b4e793b896ad1eab9dc665fc6a84a27993a34184164baf3c98` |

All other raw streams are empty with SHA256 e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855. Source-policy/CLI changes remain additive and source-preserved; this review does not rerun all old artifact identities. C100's direct-folder counterexamples remain valid preserved limits, with no dependency API repair/adoption. No generated DSP, machine/image/runtime qualification, benchmark, host probe or new Legacy18 cell follows. Runtime coverage remains eighteen selected finite profiles and zero complete Legacy18 cells.
