# C099 selective processing-analysis recovery

Status: C099_SELECTED_PROCESSING_VALIDATION_COMPLETE

The corrected allocation fixture and all 13 previously unrun CLI checks pass. Together with independently accepted C098 evidence, this completes the selected LLVM completion-event source-effect API/CLI validation. [API and limits](../../PROCESSING_ANALYSIS.md), [contract](CONTRACT_01.md), [independent report-data review](ACTUAL_REPORT_DATA_REVIEW_01.md) and [independent process review](ACTUAL_PROCESS_REVIEW_01.md) retain their separate scopes. C098's failed phase remains immutable and false.

## Correction and actual validation

Only src/processing_tests.rs changed: one event-function replacement helper and its two allocation-control callsites. The original E3 source is preserved; corrected fe10 is separately pinned. An independent exact inverse reproduces the original source. Production compiler, CLI, emitter and six other private methods remain unchanged. CONTEXT_COUNT now changes only the event context to13 words/76 fixed IR allocation bytes; BLOCK_ALIGNMENT changes only that event block's alignment to4, with72 fixed bytes. Both produce Unknown/MQC-P0002 with the intended causes. The two initial allocation controls repeat their exact accepted C098 JSON records.

One reconstructed direct-rustc compile succeeded, producing an exact executable/debug pair totaling36,799,488 bytes. The held C098 frontend rlib was reused; no Cargo/all-target/frontend rebuild ran. Only the corrected allocation method then executed: one passed,57 filtered. The accepted C098 integration3 and private6 methods were not replayed. The aggregate has ten passed methods across runs, with the original failed method still charged.

All13 actual CLI calls pass: retained/default/explicit dependency streams are byte-identical; four processing positives match accepted library JSON except supplied source paths; three request refusals likewise match; two argument and one setup refusal preserve the human route. Permitted/profile-refusal stdout/stderr/exit placement is correct. No public arbitrary-IR API was added merely to trigger unknown CLI output.

Negative-control accounting is27 actual observations /25 distinct controls:3 distinct violations and22 distinct unknowns. The two repeated observations are not new cases. Fresh primary commands are15, or18 including C098's original three. Fresh process-control executions, other private/integration replays and model replays are zero.

## Exact evidence and limits

Freeze SHA is `74d827101fc6efd9dfe6ec9d25b9615aede65176bb2f2e9fbaa658cd47c66c17`; source admission is `884aeb2102bce7cfcdd662e855a6fcd85a566ac14d465ed46122f2e0cb2d8d34`. Build receipt is `0868b2c6ae559e20a6daf78fdeec209d8071a0ea4b8d86c503513efaa86629f6`; test receipt is `76c1745e775438cff9c85d8473be27381ba7ce5953debf07fea31c95455a9ad4`. Build/test postchecks are `af2b109e363e4ddaf6b963befa7aaeedf673756769db8b4f33ead7bda5756878` / `19231c3fb8e7918ab3330b8810aa796c8f9d0f42d4513b8970b2ad2418806ff3`.

Independent report review SHA is `63a500ec013f3b4d86ef652d69931bd9178be372f4672803b81ad40991b01e6b`. The independent process-data JSON is `a17256f0617f97ccddd88a8e3fc57bd6cfd8c5de503ea0f4d7fc78362ea09854`. All actual source/history, current resource, usage/reset/time and cleanup gates pass without a percentage floor. The original runner postcheck-join source finding and read-only Windows-path inspection failure remain preserved; neither caused a compiler/test replay.

This qualifies the selected source-effect report, exact helper/loop/allocation boundaries and finite CLI compatibility. Static effects/IR allocations do not establish physical stack, machine/image/runtime admission, general alias/termination proofs, WCET, optimizer benefit, DAW or production-host behavior. No emitted DSP or audio host ran. Runtime coverage stays18 selected finite profiles and zero complete Legacy18 cells. Numerical-policy work is next on the roadmap.
