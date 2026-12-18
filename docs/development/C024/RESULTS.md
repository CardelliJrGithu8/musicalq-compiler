# C024 results: entry guard qualification

Date: 2026-10-08. Outcome: **C024_ENTRY_QUALIFICATION_PASS**. The guard prerequisite is implemented; a future cost recording body remains separate.

`campaign_entry.Entry.claim` uses only filesystem operations before admission. Any existing final receipt object refuses without parsing or changing it. Exclusive immutable reservation bytes prevent two cooperative entrants from recording simultaneously. The reservation and receipt/outcome state are rechecked before the callback and exclusive final publication. Success, failure and abandonment never unlock automatically; partial files remain retained and closed.

Explicit `recover_into` requires a valid retained terminal failure, absent final receipt and the exact expected reservation SHA. It links a fresh separate home to the old marker/outcome identities and preserves the old reservation and partial work. Active/abandoned, malformed/scalar/boolean-schema, wrong-identity and partially published states refuse. No PID/death inference or timeout-based reclamation is used. This is preservation and controlled fresh recovery, not crash-atomic publication or exclusion of unrelated writers.

The concrete `record_c024.py` places admission before review, Git identity, source reads and any subprocess. It freezes the helper/recorder/validator/tests/protocol and acceptance snapshot, then runs standard-library qualification only. C023's recording body, DLLs and timing worker are never imported or called.

| Retained result | Extent |
| --- | --- |
| Passed controls | 24 |
| Declared control unavailable on this Windows account | 1: broken-symlink creation fails with WinError1314 |
| Frozen source identities / artifacts | 6 / 76 |
| Unchanged C023 source identities / durable C023 files | 172 / 33 |
| Compiler/native audio/timing executions | 0 |

The unavailable control is explicitly unexecuted; no security permission changes or substitute passing assertion were made. Empty/corrupt/valid receipt files, receipt/reservation directories, empty reservation and outcome-only refusal pass. The actual C023 receipt is unchanged by a refused admission. The concrete successor refuses an existing receipt with forbidden subprocess spies and no artifact allocation.

Two real Python processes test a live unpublished reservation: the winner is held until the second process exits refused, then one callback publishes. Another real process exits abruptly after reserving; re-entry and recovery refuse while preserving its marker. Injected ownership changes, receipts arriving during claim/before body/during body, reservation synchronization failure and partial publication stay closed. A failed body retains its partial file and recovers into one fresh linked home; repeated or unsupported recovery refuses. The concrete timeout branch retains partial stdout/stderr and command identity in an isolated synthetic workspace with both subprocess interfaces patched.

After qualification, the actual completed successor CLI exits1 with its early existing-receipt refusal. Exact evidence/attempt byte and population snapshots remain unchanged; no second attempt is allocated. The [refusal receipt](evidence/completed-entry-refusal.json) and complete local log preserve that execution.

Producing [validation](evidence/validation.json) SHA-256 is `6fd30d862d3e3b8452c8cb0b29a950d72868efc70fef56b9ad434fa15ca0f183`. Current source/artifact closure and final reservation/outcome/receipt SHA closure pass the read-only validator. The [independent receipt](evidence/independent-review.json), SHA-256 `b37cf8a502da8e4715d036dd43e22e5958fee328b213311d6fc1c260a3a8d6e2`, binds 286 unique identities including actual completed-recorder refusal and all final entry state.

The first independent inline read used the nonexistent inherited field `completed_timing_pairs`; C023 actually records `completed_pairs`. It stopped with KeyError before receipt publication. Its source, failed log/status and exact one-field corrected reader remain under `evidence/independent-reader-01`. The corrected retained-data read passes without qualifier, compiler, audio or timing rerun and without altering any source/data/threshold expectation. This negative interpretation history remains separate from successful guard execution.

Compiler source, exact frontend pin, typed Plan, genuine Native/LLVM backends, defaults, admission, public ABI and KEEL remain unchanged. All C023 source/evidence and negative quiet history are preserved. C023 benefit is still INCONCLUSIVE with zero warmup/timed pairs; no cost campaign is retimed here. A separately reviewed/frozen producing body remains necessary, with the same quiet gate, controls and no result-dependent CPU/threshold changes.

The independent unfinished M0 provisioning gate can proceed without audio timing or language/interface changes. Local Git checkpoints and delivery identities are recorded after retained-data review; rollback removes only C024 additions and the new documentation/handoff entry while retaining history.

Local source/evidence checkpoint `9ec7720dd60204c8b3b899f445d503600a1ae12d` passes `--require-independent-review --check-git-head`; retained log SHA-256 is `59e019d7f465ef5d824d4bc0a16d5440bf353575578ae1fba9da3056cacdfc9a`. A separate [delivery receipt](evidence/delivery.json) records exact documentation, refusal and preserved-reader identities. Its follow-up changes delivery documentation only.
