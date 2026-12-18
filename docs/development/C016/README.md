# C016: public LLVM SSA literal policy

The explicit public option combines `--public-storage ssa` with `--llvm-literals interned`. It shares only exact F32 Constant words within the public block setup. Existing APIs/defaults retain Legacy literals. Public instance identity, semantic Plan/descriptor, state, events, FP policy and SSA physical context stay fixed.

```powershell
. ./scripts/env.ps1
./target/release/audioc.exe build SOURCE.aud --abi public --backend llvm --public-storage ssa --llvm-literals interned --public-events on --llvm-opt 3 --out OUTPUT
```

Interned public Legacy/Compact and native requests reject explicitly.

- [Declared experiment](EXPERIMENT.md)
- [Independent contract audit](CONTRACT_AUDIT.md)
- [Frozen independent witnesses](held-out.md)
- [Independent review](INDEPENDENT_REVIEW.md)
- [Results and limits](RESULTS.md)
- [Retained execution](evidence/validation.json)

The root-owned recorder freezes and archives sources before generating any candidate. Separate read-only machine and retained-data review follow execution. The final retained check is `python scripts/validate_c016.py --require-machine-audit --check-git-head`; it verifies saved evidence rather than rerunning generated code.
