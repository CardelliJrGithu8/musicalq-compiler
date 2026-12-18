# C083 source acceptance

Status: C083_SOURCE_ACCEPTED

Accepted freeze SHA-256: `0c73479336ec4bb15ec51aad685964124b799031d52e0e04b5c257c0d5855789`.

Root integrates the following independent source reviews, completed before compiler, containment-test or generated-DSP execution:

- Native reviewer inspected the three maintained emitter changes against saved originals and the retained C080 proposal. Both Program-only APIs derive Plan and certified Legacy layout internally; None behavior and ordinary emission text are preserved; event publication follows final state copy-out. No findings.
- Native reviewer checked the machine reviewer's Rust integration test, including exact eligibility error causes, Incoming/Computed root distinctions, structural fault causes, COFF/function/data distinctions and diagnostic schema. The capture provenance finding was fixed: a `Command::status()` error records launch state as unknown rather than falsely asserting no launch. Final test SHA-256: `53cfdf36ad15d643e5ea0ae55174480fb83ddc8137ae7406393c2f339b673459`.
- Root, native and machine reviewers inspected the link reviewer's Windows Job runner. Fixes made before execution include the SYNCHRONIZE access right, process-exit memory-sampling race, final output draining, actual six-example inventory, an immediate post-executable-hash usage gate and precise test/tool execution labels. Final runner SHA-256: `5847c59f9d9755cc4f7771f64e2dc0d3634c07652a6a6d428cf58f1f3e8fbba5`.
- Root and native reviewer inspected the machine reviewer's five direct Job smoke tests. They check success/nonzero streams, assignment/limits, deadline cleanup, a lingering descendant and bounded drain plus primitive nested-file overflow detection. They do not establish command-layer overflow-kill coverage. Smoke source SHA-256: `27d74baae218dff2adbad8b3482e1e3a975a991bfa50a41dc1ef7fc7754b5997`.
- Native reviewer independently checked the final physical freeze: all 289 hashes match, including eight unchanged C075 tools. Four actual compiler namespaces contain frontend 14, compiler 28, tests 60 and examples 16 files; all six root Rust examples are included. Its recursive literal scan found 181 references/67 unique targets with none omitted, and all 23 optional configuration records match. The 92 before copies, 20 baseline copies and two unexecuted runner drafts are separate archival inventories, not compiler roots. No findings.

These are internal independent subagent reviews, not Claude delivery or product approval. Each source author is identified above; no author supplies their own independent review. Root additionally reviewed the source and the test/runner changes. Physical hashing of tool/input bytes is not output-pool storage or execution evidence.

The scope and prospective resource controls are in [SCOPE_01.md](SCOPE_01.md). Fresh ordinary usage/reset/time and actual disk/RAM observations are still required before work. No account-percentage floor applies. Compiler/object tests, containment controls, machine admission, linked-image admission and actual DSP execution remain separate claims. This acceptance permits only the declared containment and source/IR/object qualification; it grants no generated-DSP execution authority.
