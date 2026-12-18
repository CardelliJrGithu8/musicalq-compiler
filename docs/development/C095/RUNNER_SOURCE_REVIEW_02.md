# C095 runner source review addendum

Status: C095_RUNNER_SOURCE_ACCEPTED

Findings: none in the unchanged runner. This addendum corrects the witness-authorship attribution before source freeze; it does not accept a pending witness revision or establish an execution result.

The accepted runner remains `scripts/c095_validate.py`, 29,719 bytes, SHA-256 `dead62add6bfd51cd8d51e306d603114b75d7c222b262751137a9c70927a898e`. Its AST parses, and its physical bytes are unchanged from review01. `RUNNER_CONTRACT_01.md` remains 4,856 bytes / SHA `6e12e0a08f5090aca5067185d38facf23d3c2586f0723ba1c690ec5a7627de8f`.

The current `SCOPE_01.md` is 4,449 bytes / SHA `05fbe0702dae2c5eb9cd2a6bfd913d2e1f298f4b012542974bacd3db6734f64d`. It correctly discloses that the new witness author also authored the held C090 engine. The witness therefore is **not independently authored verification of that engine**. References in review01 suggesting independent witness authorship are superseded by this disclosure. Independent source/data review and source-derived literal expectations remain distinct from shared implementation authorship.

The original scope is preserved exactly at `artifacts/development-C095/source-history/SCOPE-before-author-overlap-01.md`, 4,199 bytes / SHA `64192e4db56067da6f9667f40f271b3e97fbe2b473596b4e9bf9b43dda775ceb`. Review01 remains unchanged: `RUNNER_SOURCE_REVIEW_01.md`, 10,776 bytes / SHA `f44ae1a1b3d4160a61c36fb95652cafff9f8665c4d6a8afa494a2fb2b5a89df1`.

Root's separate `INDEPENDENT_EXPECTATIONS_01.md`, 4,853 bytes / SHA `2d94a2ad76866255e5df35fd1fbdef25582c1e7a4fe8acc8de84813f22744eab`, derives the finite completion roots, raw tokens, capture/commit order, output/tail, refusal and FP obligations from canonical sources. Its author authored the runner, not the engine/witness, and does not independently accept its own runner. This reviewer independently accepts the runner; the separate peer witness review and later independent retained-data review supply their own bounded authorities. No shared-author implementation output becomes an independent oracle merely through a different filename.

All other review01 runner findings remain: normal immutable composition, preserved parent/input/structural joins, shared finite budget, 24 baseline calls / 762 baseline frames plus twelve targeted probes, separately validated control credit, exclusive bounded evidence/failure retention, inherited resource holds plus 32 MiB output / 1 MiB temp, and actual usage/containment/postcheck gates. No execution-path, count, resource threshold or runtime authority changes accompany this attribution correction.

No project imports/functions, VM calls, campaigns, tools, models, host/DSP or Git CLI were executed for this addendum. The pending witness correction requires its own exact source acceptance before integrated freeze acceptance. C094 closed roots and review01 were not changed.
