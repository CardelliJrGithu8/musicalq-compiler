# C013: native compact public storage

The previously rejected eight-voice BLEP/ADSR/filter synth now builds through an explicit Native public option. Its actual processing frame is 680 bytes, or 712 with events, while its public instance stays 420 bytes. Every scalar operation and deferred state commit retains its original order.

```powershell
. ./scripts/env.ps1
./target/release/audioc.exe build docs/development/C013/poly.aud --processor Poly --abi public --backend native --public-storage compact --public-events on --out artifacts/poly-compact
```

Existing public APIs retain legacy storage. `public::build_with_options(..., events, Storage::Compact)` exposes the same option. Compact requires Native; LLVM compact, NativeAllocated, internal compact and compact check/inspect/render requests fail explicitly before emission.

The accepted generated-code gate passes 90 release tests and 782 complete inherited binary comparisons. Seven compact DLLs and four trusted-assembler cases pass. A fresh independent typed dyadic timeline, existing effect timeline and separately labeled Poly reference differential cover exact samples/state/parameters, events, partitions, rates and full caller MXCSR restoration. Root and independent raw byte readers agree on all 11 processing frames and unwind records.

[Results and limits](RESULTS.md), [frozen protocol](EXPERIMENT.md), [independent review](INDEPENDENT_REVIEW.md), [execution record](evidence/validation.json) and [root raw audit](evidence/root-pe-check.json) retain the evidence. The first test-pointer compilation failure and a later reader path-spelling rejection are preserved. The final data validator uses a separately reviewed read-only path adapter:

```powershell
python scripts/validate_c013_delivery.py
python scripts/validate_c013_delivery.py --check-git-head
```

This establishes selected Native admission and finite exact behavior. Speed, callback deadlines, listening, DAW/KEEL, concurrent mutation, broad language parity and other operating systems remain unverified. LLVM literal interning is a separate next question; Claude's lanes/probes/control-block work stays unmerged.
