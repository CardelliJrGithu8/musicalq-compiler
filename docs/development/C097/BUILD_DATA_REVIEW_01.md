# C097 retained build-data review

Status: C097_BUILD_DATA_ACCEPTED

Findings: none within the retained Cargo inventory/artifact scope. Root's actual fresh build completed once; this review did not rerun Cargo, a project helper, a source guard, test executable or compiler command.

| Retained record | Bytes | SHA-256 |
|---|---:|---|
| A97/build/RECEIPT_01.json |81,401|`3a77c50b96a5cc832e4bc9bb9d6a1df5b3a49c0bbf2533327134d5751ae9336f`|
| H97/BUILD_POSTCHECK_01.json |55,470|`c4a8ec86136f19160c62241741fb48a45339f94dd992ec87c8df1f8e236f01f1`|
| A97/build/CARGO_TARGETS_01.json |80,043|`0e6a5bafdbc68255afb12b9e1a19622ecaf3bb91ca2e3d5e9eff14a970344387`|
| A97/build/cargo.stdout |80,361|`31a35d6e0430d1869792aa658ea4184010887697187a562a0b08a0fab12f79d7`|
| A97/build/cargo.stderr |357|`9dd148fd9948b016a9eb25ff8c2fb7da49f7444603bffce6e7c2833a429f76fa`|
| A97/build/cargo.invocation.json |56,145|`6c65e8c8a629269b56376b418dab1d38bc19ce196c89d6168948518221edc0fa`|
| A97/build/cargo.result.json |50,056|`a5009848a88aa8ca32fb4155057547cfeef59f577d8c93cd68a59a49b1be2fd3`|

A97 is artifacts/checkpoint-C097-01 and H97 is artifacts/development-C097. Receipt, inventory, command result/stdout, INPUTS and source-freeze joins match their current physical hashes. The freeze is `db2894f659cf1edf558dc1ed64dad237cc9387a49cf0359cc538def64c697c7a`; integrated source review is `e1982e133ead80f68ffecc772f79527ded02929b07075884cbbcdf8d8f246e04`. INPUTS remains `2f24b66f7731f142acb5d887db5e690ed5d16c0e38b8f508c198511a918ba9a6`, runner ac06e424 and helper5f41e1d3 as declared by the receipt.

## Independent retained-data checks

Python's standard JSON parser decoded every raw Cargo stdout record. There is exactly one successful build-finished,41 compiler-artifact rows, one build-script-executed record and22 compiler-message records, all warnings. No error diagnostic occurs. The complete artifact rows equal both receipt.targets and inventory.targets. Target name/kind/test-profile/source-path signatures equal the40 actual retained C083 signatures plus exactly the c097_diagnostics integration-test signature; this is a comparison of actual records, not an inference from --all-targets.

The kinds are29 test,6 example,3 lib,2 bin and1 custom-build records. The six current example names and source identities are allocation_benchmark, batch_benchmark, block_benchmark, inspect_public_object, interval_benchmark and tick_compile_inputs under the frozen examples directory. Every reported filename/executable is inside the isolated B97 build root. The exact union is82 unique files, equal to the receipt and inventory maps. Fresh streaming hashes and physical sizes match all82 rows, totaling903,808,540 bytes. Canonical sorted compact JSON of artifact_files has SHA-256 `78e32ad688fee131310594266b709442013f56d13ec552b5ed3e0073d1652e5f`. This covers Cargo-reported outputs, not every unreported intermediate file in B97.

The unique selected diagnostics harness is B97/debug/deps/c097_diagnostics-c4067a565eaf579c.exe, SHA `b0079c240b055e01c069ad2f69597c29089edbeda304dacead6bf2d6be3b5876`. The unique normal CLI is B97/debug/audioc.exe, SHA `9acf073749228f4b650938f13fe0ccbdfce13df744b85253482bc411623e73c5`. Both agree with their actual Cargo rows, the full file map and inventory; neither was executed by this review.

The22 warning identities, compared as level/message/code/source-file sets with multiplicity, equal the retained C083 warnings exactly: none added or removed. This does not claim a warning-free build or byte-identical line-number/rendered diagnostics after source changes.

## Command/postcheck joins and limits

The retained invocation is pinned Rust1.90.0 Cargo with `test --offline --locked --all-targets --no-run --jobs 1 --message-format=json`, working in the compiler root. Actual command exit and expected exit are0, no timeout/stdio overflow/action error is recorded, cleanup_verified is true and close errors are empty. Stderr reports the unoptimized test profile finishing in55.89s; this is build observation, not a compiler-performance benchmark. Rust dependency build scripts and compiler/linker tools can execute within compilation; --no-run does not mean no build-time processes.

The build postcheck has action_error null/errors empty and binds the exact receipt/freeze. It records a successful full epoch check of1,008 historical logical expectations, three immutable aliases,1,034 physical sources, namespace counts14/16/29/61, nine tools,23 configurations and all76 closed C096 files/6,654,367 bytes. Its usage observation is ordinary allowed, age74 seconds, reset1793293898, no remaining-percentage floor. Recorded resource errors are empty; B97 has930,379,848 bytes against2GiB and output1,447,514 against64MiB. This review checks the retained postcheck joins; it does not replay those guards or claim current resources from an old sample.

This build phase compiles the selected and unselected test/example targets without executing those target harnesses/examples. It establishes compilation and artifact identities only. The planned real check-CLI/library tests remain separately admitted and must supply their own outcomes; no generated-DSP, runtime, performance or complete-language qualification follows from this review.

## Reviewer independence

The reviewer authored diagnostic core source, but not the runner, Cargo inventory producer or retained raw build records. This is independent stdlib Cargo/artifact-data analysis, not independent validation of the core's semantics. Root's core/source/process acceptance and later actual diagnostic test reviews retain their separate scopes. Only ordinary file reads, streaming hashes and JSON/signature comparisons ran. Only this new review was written; no rebuild, project import/function, test, model, host, generated DSP or Git command executed.
