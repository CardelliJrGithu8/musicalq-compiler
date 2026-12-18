# Toolchain and CI inventory

`scripts/toolchain_inventory.py` records the current repository's declared source/toolchain inputs, actual tool-file identities, selected SDK library directories and conventional CI configuration paths. It uses the Python standard library, launches no child commands, fetches or installs nothing, and writes one exclusive JSON report bounded to 1 MiB. Existing reports are never overwritten.

From the repository root, select an existing source/tool reference and its exact SHA-256, then choose a fresh output filename whose parent exists:

```powershell
& 'C:\Python313\python.exe' -I -E -B scripts/toolchain_inventory.py `
  --source-freeze docs/development/C104/SOURCE_FREEZE_01.json `
  --source-freeze-sha256 88b74f0c26574fa996a410773b09d300235d11457b7804258a29e8e24e430aad `
  --out artifacts/toolchain-inventory-new.json
```

`--root` defaults to the script's repository root. The input is an explicitly selected reference, not an independent certificate: hash equality reports byte identity against that reference. The collector does not execute the tools, validate their executable format or confer permission to build/load/run anything. Its `commands_executed:0` counts child commands launched internally; the caller's Python invocation is separate. `execution_admission` always remains false.

The versioned JSON schema is `musicalq.toolchain-inventory.v1`. It separates compiler-build dependencies, emitted-artifact construction dependencies and generated runtime dependencies. Current Native artifact construction still invokes Clang/LLD version checks, objdump and readobj; the runtime host's Windows loader dependency is distinct from generated DLL import requirements. Source observations are explicitly bounded literal anchors, not an independent Rust semantic analysis.

For Git transport, the collector compares the manifest's frontend Git URL and revision with the complete lockfile source identity. It parses the historical provisioning helper's literal `PIN` through the Python AST without importing or running that helper. At C104 the helper targeted 63963bb while compiler declarations used 5555187. C155's accepted frontend is a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8; the unchanged helper still targets 63963bb. Preserve that historical helper's scope rather than use it as a current-pin bootstrap.

The [historical C104 current-machine snapshot](development/C104/TOOLCHAIN_INVENTORY_01.json) records its then-current inputs:

| Layer | Actual inventory observation | Remaining evidence |
|---|---|---|
| Tool files | All 9 selected tools match reference SHA-256 values | This inventory performs no version/functionality/feature probes |
| MSVC/Windows SDK paths | All 3 declared `LIB` directories are present | Individual library compatibility and fresh-machine compile/link remain untested here |
| Frontend declarations | Manifest and lock agree on 55551872c837bba9b8aef4390ea86ed459f607aa and the complete source URL | Declaration consistency is separate from source/cache provisioning |
| Historical source provisioner | Literal 63963bbcaf10b6cf01e1df1909239981d4a192a1 differs from current declarations | A current-pin clean-machine tool/source bootstrap remains open |
| Repository CI configuration | No inspected conventional configuration exists | Hosted-service access and actual jobs are not checked |
| Target/runtime | Windows x64 is declared; Python process platform/width are recorded | Native CPU/OS features, cross-target status and generated runtime remain untested by this collector |
| Sanitizers | Not probed | Runtime presence, supported features and actual instrumentation coverage remain open |

Conventional CI inspection covers flat `.github/workflows` YAML files, `.gitlab-ci.yml`, `azure-pipelines.yml`, `Jenkinsfile`, `.circleci/config.yml` and `.buildkite/pipeline.yml`. Missing configuration does not imply that hosted services are unavailable. A present workflow does not imply a valid job or a passing run. Unreadable or nonplain paths remain distinct from missing paths.

Reads are bounded and reject UNC/device path prefixes, symlinks and reparse points. The selected reference rejects duplicate/nonfinite JSON and mismatched identity. SDK declarations must be absolute. Seventeen directed metadata controls cover reference/tool mismatches, parser causality, source/target/SDK distinctions, CI claims and report-write limits; source-only review covers additional branches without claiming exhaustive fault testing. See [results and limits](development/C104/TOOLCHAIN_INVENTORY_RESULTS_01.md).

This completes the explicit local metadata-inventory slice of M0. C286 separately exercises the installed AMD64 SDK and AddressSanitizer runtime with bounded host probes. Fresh-machine provisioning, actual CI execution and generated-DSP qualification remain separate roadmap work. [C286 results](development/C286/RESULTS_01.md)

## C155 private relative source observation

The additive `project.private_relative_export` observation supports a dependency `path` plus `[package.metadata.musicalqlang]` declarations `revision`, `export-manifest-sha256`, `source-content-id` and `export-path`. Lexically canonical relative paths use forward slashes, no empty/dot/parent components, backslashes, colon/invalid Windows path characters, control characters or trailing dots/spaces. This is not a complete filesystem-alias proof. The dependency must equal `export-path + "/crate"`; revision/hash fields require complete lowercase hexadecimal values. A consistent declaration is classified `dependency_source_kind: "private_relative_export"`. Invalid/mismatched declarations stay `other_or_undeclared` with explicit null/false observations. This is declaration syntax/consistency, not source verification or Cargo resolution.

For this path transport, `frontend_revision` reports the declared metadata revision. `lock_frontend_revision` and `frontend_lock_matches` remain **null**, including when an inconsistent lock supplies a Git source. A path lock has no revision or content proof. The separate `local_lock_package_matches` compares the bounded-read declared crate Cargo.toml's package name/version with exactly one source-less musicalqlang lock entry. Missing/unreadable package metadata stays unknown; a differing version/name or a source-bearing lock entry cannot match. No semver solver or Cargo dependency resolution is claimed.

The report records the selected package manifest's file observation, canonical dependency/export paths and declared identities, but `package_source_integrity` and `cargo_dependency_resolution` remain `not_checked`; `qualified_verifier_executed` is false. The collector does not inspect the full export, import payload code, execute build.rs, verify its supplied export hash against that export, or qualify a package merely because a version matches. The supported C155 verify/build wrapper and language-owned qualified verifier own those checks. `execution_admission` remains false. Git observations and the v1 schema name remain compatible with historical C104 reports, which are not rewritten.

Four additional synthetic test methods cover valid path observations without integrity claims, path/metadata mismatch, noncanonical/invalid declarations and local-lock version/source mismatch; existing Git controls remain. Validation of this source successor is pending. To run a fresh campaign without touching the retained C104 directory, set `MUSICALQ_TEST_ARTIFACT_ROOT` to a caller-owned fresh root; the controls exclusively create its `toolchain-inventory-controls` child. The historical fallback still refuses an existing control directory.
