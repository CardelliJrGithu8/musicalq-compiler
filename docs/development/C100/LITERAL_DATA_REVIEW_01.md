# C100 independent literal numerical-data review

Status: C100_LITERAL_DATA_ACCEPTED_WITH_SCOPE_LIMITS

Root reviewed all145 literal JSON lines:144 observations and their summary. The separate harness author reviews actual process control. Root authored the launcher and this independent primitive data reader, and did not author the numerical harness or use a compiler/reference function to generate expectations during review. No compiler, numerical case or old campaign was replayed.

The actual capture completes every declared call:36 fold_node,36 source compile/Plan lower boundaries,36 explicit fold_constants and36 reference ticks. API/infrastructure errors and skipped observations are zero. Every installed caller word matches its requested mode; every outer word is restored exactly. The raw-word reader independently checks manual nearest/directed literals, all initializer/state words, actual changed/new status fields, discrepancy causes, order/counters and final summary. It retains its own source/hash and actual receipt/stdout bindings in LITERAL_DATA_REVIEW_01.json.

| Actual boundary | Observations | Word differences | Caller-word changes | Distinct directed-word matches |
|---|---:|---:|---:|---:|
| Direct frontend fold_node |36|8|25|8|
| Ordinary source compile/Plan transport |36|0|0|0|
| Explicit frontend fold_constants |36|8|25|8|
| Guarded reference tick |36|0|0|0|

The two direct folding boundaries account for all50 affected observations and66 individual discrepancies:16 word differences and50 caller-state differences, with both causes present in16 observations. Every word difference matches the predeclared distinct directed-rounding word. Every changed caller word differs only by newly raised precision status0x20. No mode/control or other status bit changed; this is a literal observation for these selected inputs, not a general exception proof. Exact i32::MIN is an exact-representation control; the pre-existing sticky mode distinguishes flag preservation from newly raised flags.

For example,16777217 under caller0x5f80 directly folds to0x4b800001 rather than nearest-even0x4b800000, and its after word is0x5fa0. Both direct folders show that result. The ordinary source boundary and guarded reference output produce0x4b800000 and preserve0x5f80 for the corresponding selected observations. Their actual initializer, state and retained dynamic-conversion predicates also pass. The frontend worker's own mode was never measured.

This falsifies the candidate whole-boundary invariant for direct unguarded folding on these exact artifacts. It does not establish a Rust-language violation, a normal compilation failure, generated-DSP behavior or a numerical policy for every Program. Neither direct frontend folder is introduced into the production compiler by this experiment. Preserve the counterexamples and version the compiler's actual numerical contract; any future compiler-owned folding boundary must qualify caller-mode/flags and transport semantics explicitly before adoption. Do not patch the read-only frontend or change working runtime semantics merely to erase these observations.

No subnormal/NaN arithmetic, wider types, optimized backend, emitted DSP, linked image, public/DAW host, block partition or timing qualification follows. Existing runtime coverage remains18 selected finite profiles and zero complete Legacy18 cells. Actual process/source/resource/usage/cleanup review and a final checkpoint remain separate obligations.
