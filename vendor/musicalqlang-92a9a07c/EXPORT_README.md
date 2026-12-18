# Private MusicalQLang frontend source projection

This private source tree contains exact Git blob bytes selected by unchanged-manifest-crate/2. Check source-export.json against an independently supplied SHA-256 and full source revision before use. Hashes alone check integrity; use trusted Git-store comparison to verify the claimed commit and Git modes. Neither mode authenticates authorship. Windows has no equivalent physical executable-bit check.

Point an isolated consumer's explicit path dependency at crate/. The exporter does not change any canonical Git dependency or lockfile. A path dependency changes Cargo transport identity. Retain the prior manifest and lockfile when recording a consumer trial.

The original Cargo manifest, build.rs, Cargo configuration, toolchain file and lockfile are unchanged. A dependency's Cargo configuration does not automatically set the consuming workspace's flags. Record the actual invocation and toolchain.

Integration tests, evidence, Git history, native decoder, LLVM, Rust toolchains and runtime binaries are excluded. cargo test here is not the canonical language regression suite. Source transfer is not a successful full Git checkout, rebuild, DSP execution, ABI adoption, performance result or release qualification. No public distribution or license permission is granted.
