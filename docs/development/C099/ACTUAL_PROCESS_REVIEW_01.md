# C099 actual process and gate review

Status: C099_ACTUAL_PROCESS_DATA_ACCEPTED

Root independently inspected Machine's actual runner outputs with stdlib-only metadata scripts. The accepted retained review is H99/ACTUAL_PROCESS_DATA_REVIEW_02.json, 20,592 bytes, SHA `a17256f0617f97ccddd88a8e3fc57bd6cfd8c5de503ea0f4d7fc78362ea09854`. Root authored the selector and contract, but did not author the runner or held Job/capture helper. Machine's independent review accepts the selector; the separate report-data review covers actual report/CLI semantics with its own authorship exclusions.

All 15 fresh process records match the planned inventory: one rustc command, one exact allocation-method command and 13 CLI commands. Actual exits are nine expected0 and six expected1, with creation/assignment before resume, no process error, timeout, capture overflow or handle-close error, and verified cleanup throughout. Invocation and raw-stream identities/lengths match the results, combined captures remain within2 MiB and actual launch source/executable identities match. Source/resource/usage gates pass before launches and in both independent phase postchecks. The clean build postcheck binds the exact build receipt before the test phase.

Fresh independent hashes match all 1,095 frozen physical sources /493,874,749 bytes and both new executable/debug artifacts. Full phase records cover unchanged C09865/C097139 sealed memberships and the exact source alias. Every inherited resource error set is empty. The maximum recorded usage age is53 seconds, with actual ordinary permission/reset1793293898 and no percentage floor. Minimum observed free C is130,412,457,984 bytes; D958,567,677,952 bytes. All new output/build/temp and inherited caps pass.

The maximum reported Job peak committed memory is587,448,320 bytes, below the held4 GiB bound. The 34 reported lifetime Job processes are not simultaneous process count. Rustc's residual primary-exit descendant was terminated and cleanup verified. These observations are process accounting, not audio callback or performance evidence.

The first independent inspector failed because it compared Windows relative-path separators with slash-separated planned labels. Its original inspect_process_data_01.py and PROCESS_INSPECTION_FAILED_01.json remain preserved. Successor02 changes path normalization and its output target; all other process/source/resource checks are unchanged. This was a read-only review failure, not a compiler/build/test failure, and no compiler/test/CLI was replayed.

Receipts account for ten passed methods across qualified runs and27 negative observations /25 unique controls while keeping old C098_test_phase_passed false. The inspector executed no project compiler, Rust test, CLI, host, model or generated DSP. No runtime, physical-stack, machine/image or performance permission is inferred from this source-analysis validation.
