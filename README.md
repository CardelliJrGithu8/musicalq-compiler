# MusicalQCompiler

**Free for noncommercial use only.** Commercial use requires a [paid licence](COMMERCIAL.md).

MusicalQCompiler is a compiler back end for [MusicalQLang](https://github.com/CardelliJrGithu8/musicalq-lang),
a small language for audio DSP. It reuses the language's front end for parsing, diagnostics and program meaning,
then does its own planning and code generation:

```text
.aud source -> MusicalQLang front end -> verified Program -> shared scalar Plan -> Plan verifier
            -> LLVM, or the compiler's own x64 encoder and COFF writer -> LLD -> native DLL
```

Both code generators build real Windows x64 DLLs from the same Plan, and the test suite compares them
against a reference evaluator sample for sample. The native path needs no LLVM at code-generation time.
It encodes its own instructions and writes its own object files.

MusicalQCompiler is developed by Cardelli Plugins.

> **Status: 0.1 prototype.** Windows x64 only. The supported language subset, the ABIs and the command
> line are still changing. Files under `docs/development/` are dated development records and test
> fixtures kept from how the compiler was built. Read them as history, not as promises.

## What is here

| Path | What it holds |
|---|---|
| `src/` | Plan construction and verification, the reference evaluator, the LLVM and native back ends, the object and DLL writers, the build cache, and the `audioc` command line |
| `vendor/musicalqlang-92a9a07c/` | The exact MusicalQLang front-end source this compiler is pinned to, with its export manifest |
| `vendor/keel-*` | Parts of the [Keel](https://github.com/CardelliJrGithu8/keel-audio) framework used by the native VST3 host tests |
| `examples/` | Example `.aud` programs and Rust benchmark and inspection programs |
| `tests/` | Rust integration tests, native host tests and their fixtures |
| `scripts/` | Build, validation and evidence scripts, including the verified Cargo wrapper |
| `ARCHITECTURE.md`, `docs/` | The compiler boundary, ABIs, diagnostics, numerical policy and processing analysis |

## Build

You need:

- Windows 10 or 11, x64
- Visual Studio Build Tools 2022 with the C++ workload and the Windows SDK
- Rust 1.90.0 (pinned by `rust-toolchain.toml`)
- LLVM 22.1.8 (`clang` and `lld-link`) for the LLVM back end and for linking
- Python 3.11 or later

The supported way to build checks the vendored front end against its manifest before and after Cargo runs:

```powershell
git clone https://github.com/CardelliJrGithu8/musicalq-compiler.git
cd musicalq-compiler
python -I -S -E -B scripts/verified_cargo.py --cargo cargo --target-dir target build
```

A plain `cargo build --release --locked` also works but skips that check.

## Use

```powershell
audioc check SOURCE.aud
audioc check SOURCE.aud --diagnostics json
audioc build SOURCE.aud --backend native --out BUILD
audioc render SOURCE.aud --backend native --seconds 1 --expect-native-image BUILD\native.dll --out RENDER
audioc build SOURCE.aud --abi public --backend llvm --out BUILD
audioc numerical-policy
```

`--backend native` uses the compiler's own x64 encoder; `--backend llvm` goes through LLVM. `--abi public`
emits the opt-in public module ABI (`aud_query`, `aud_prepare`, `aud_reset`, `aud_release`, `aud_set_param`,
`aud_process`). [ARCHITECTURE.md](ARCHITECTURE.md) documents the internal and public ABIs, the supported
source subset and the floating-point environment that generated code installs.

## Tests

Point `MUSICALQ_TEST_ARTIFACT_ROOT` at a new, empty folder for each run, then run the suite:

```powershell
$env:MUSICALQ_TEST_ARTIFACT_ROOT = "$env:TEMP\mqc-test-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory $env:MUSICALQ_TEST_ARTIFACT_ROOT | Out-Null
cargo test --release --locked --no-fail-fast
```

To run one test target through the integrity-checked wrapper instead:

```powershell
python -I -S -E -B scripts/verified_cargo.py --cargo cargo --target-dir target test --test-target cl09_pin
```

On a fresh clone some tests fail, and that is expected. They fall into three groups:

- tests that compare against byte-exact native images and development evidence retained outside this repository;
- tests that need launcher-provided inputs from earlier milestones;
- tests pinned to an older MusicalQLang revision.

The back-end comparisons against the reference evaluator and the rest of the suite run from the files here.

## Licence

This revision is source-available under the [Cardelli Noncommercial License 1.0](LICENSE).
You may use, modify and share it for noncommercial purposes under those terms.
For commercial use, including internal business use and building commercial products,
[request a paid licence](COMMERCIAL.md) from Cardelli Plugins before starting.
Earlier versions remain available under the terms granted for those versions.

The vendored MusicalQLang front end and Keel parts under `vendor/` are covered by the same licence as this
repository. Their export notes describe how they were copied; the wording there about private use predates
this public release.

## Contributing

Issues and pull requests are welcome. Read the [contributor terms](CONTRIBUTING.md)
before submitting a contribution.
