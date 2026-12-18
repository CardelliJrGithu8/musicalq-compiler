# C032 primary compiler integration

C032 adopts the qualified C028–C030 Plan/reference/internal Native table implementation and tracked frontend Git pin, plus C027's two deterministic LLVM object tokens. [Results](RESULTS.md) record the fresh 32-target / 154-case qualification, the preserved first failure, exact primary intake and local cache provisioning.

Ordinary build/render commands retain their numerical options. Table-bearing machine emission is a library-only explicit factory:

```rust
let plan = musicalqcompiler::compile(source, None)?;
let artifact = musicalqcompiler::artifact::build_table_native(
    &plan, std::path::Path::new("artifacts/my-table"),
)?;
```

A table-bearing factory call requires a fresh output directory; it emits internal nonallocated Native opt3 tick/block/query modules. Ordinary CLI/default/public/allocated/LLVM emission refuses nonempty resources, including unused/folded tables. Check/inspect/analyze use the admitted source/Plan subset. No CLI table-emission selector is implemented.

The copied validated CLI is available under `artifacts/development-C032/compiler/audioc.exe`. For source-based development, the existing `scripts/env.ps1` uses the provisioned primary offline cache:

```powershell
. ./scripts/env.ps1
cargo run --release --offline --locked --bin audioc -- check examples/recurrence.aud
```

The above source-development command is an instruction, not a second qualification run. Read [actual data review](DATA_REVIEW_01.md), [promotion](PROMOTION_01.json), [provisioning](PROVISION_01.json) and [failure/recovery](RECOVERY_01.md) for concrete evidence and limits. Keep both managed C032 worktrees and their ignored evidence; archiving them would discard retained bulk artifacts.
