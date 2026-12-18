# C024 independent campaign-entry review

Date: 2026-10-08. Scope: successor recorder admission and retained standard-library tests. This review does not authorize a native build, generated-code invocation, quiet retry, timing, frontend/ABI change or default promotion.

## Observed predecessor gap

The committed C023 recorder checks the final receipt only when exclusively opening its publication path. It can therefore issue Git/Rust tool queries, allocate another attempt, build and prepare native workloads before discovering a final receipt. C023's source, accepted/rejected records, quiet admission limits and zero-pair outcome remain frozen. Correcting the entry boundary belongs to a successor.

## Required successor boundary

Admission must finish using only standard-library filesystem operations before any tool/process, build or native invocation. A final receipt path of any form must refuse entry; refusal cannot depend on its JSON being valid. A directory, empty/truncated file, symlink or broken symlink must count as occupied. The same rule applies to a reservation whose validity cannot be demonstrated.

An exclusive reservation must serialize cooperative entrants. The entrant must recheck receipt occupancy after acquiring the reservation, closing the stale-check race between its first check and exclusive acquisition. A failed post-acquisition check must retain or release only the reservation it can prove it created; it must never erase another entrant's reservation or old evidence. Failure before a reservation token is fully durable must remain a visible occupied reservation and fail closed.

Normal entry must refuse an abandoned or failed reservation. Recovery is an explicit filesystem-only operation, separate from measurement, with exact campaign/attempt/token identity, refusal when a final receipt exists, preservation of the old reservation and all attempt records, and no claim that a PID proves the owner has exited. Recovery must not silently retry a quiet rejection, change thresholds, select another CPU or invoke the frozen C023 recorder.

## Required executable evidence

Tests must exercise observable safety failures, using temporary directories and forbidden-operation spies, rather than merely mirroring helper implementation. Required cases include ordinary existing receipts, malformed/empty/directory/broken-symlink receipt forms where the platform supports them, occupied/partial reservations, concurrent cooperative entrants, receipt creation between the first occupancy check and reservation acquisition, receipt creation after acquisition, refusal after successful publication, explicit failed/abandoned recovery and identity mismatch or repeat recovery. Refusal and recovery must preserve original bytes and demonstrate zero tool/build/native callbacks.

The successor's present scope may stop at a guarded, non-producing recorder scaffold. If so, its accepted entry must explicitly report that native execution is not implemented and must not invoke a predecessor through an intermediary. Tests and documentation must distinguish entry safety from performance qualification.

## Review state

Initial review is complete. Source acceptance and retained-data acceptance are pending the concrete successor source and root-owned tests. No compiler/native tools or campaign scripts were executed by this reviewer.

## Concrete source acceptance

`C024_SOURCE_PROTOCOL_ACCEPTED`

The concrete successor is restricted to guard qualification. `Entry.claim` uses standard-library filesystem operations before the successor reads review/HEAD/source or runs any subprocess. `lexists` treats every existing receipt entry as occupied, without parsing. Exclusive reservation creation and subsequent ownership/receipt checks serialize cooperative entrants. Reservations are persistent; neither normal failure nor publication unlocks them. A receipt or outcome appearing before a body prevents body entry; publication is exclusive and a partial file stays closed.

Source review found and resolved three issues before any test run: recovery had checked only the reservation digest rather than its structure/home identity; a control-process timeout could lose captured output; and the initial concurrency test could release the winner before the losing entrant tried admission. Recovery now deliberately refuses absent/malformed/scalar metadata, noninteger schema, wrong home/token/digest, missing or incompatible terminal outcome, existing receipt, occupied destination and related output homes. Timeout handling retains partial output and command identity before recording failure. The concurrency test now requires the loser to exit with its refusal while the winner remains live and unpublished, before releasing the winner.

The tests include the actual C023 receipt and concrete successor refusal with forbidden subprocess spies, unchanged bytes and absent artifact allocation; valid/malformed/empty/directory receipt forms; occupied/partial reservations and outcome-only closure; accepted single publication; late receipt/publication collision and owner changes; injected synchronization/partial-publication failures; a body failure followed by explicit fresh recovery and repeated-destination refusal; malformed recovery metadata; a genuinely abandoned Python process; the live two-process reservation witness; and receipt arrival during reservation creation. Outside-workspace and noncanonical-home controls cover the new home restriction. The broken-symlink test may be reported unexecuted when Windows privileges are unavailable.

The reviewed identities are:

| Source | SHA-256 |
| --- | --- |
| `scripts/campaign_entry.py` | `07f8b30e9d89b212174ac719d014ea6c23bb9d8d0db2f1547d2ee0838c9ef0d1` |
| `scripts/record_c024.py` | `5239587f80807c7d485efa7c9adbe5b600b411f66d279142ceee8e43a92d783b` |
| `tests/campaign_entry.py` | `17a335fb3423d677eb9c32852401139dff36642a000036e106f8839a851dd13b` |
| `docs/development/C024/EXPERIMENT.md` | `60dd098f999add2694a1f4b9e290262365da9ff87639b5104f041b68b8611971` |

This accepts root-owned source-frozen standard-library qualification only. No test/campaign script was executed by this reviewer. The guard does not exclude a writer that ignores its reservation, prove crash-atomic publication, reclaim an abandoned process, or implement a future performance campaign. Recovery can link a retained failure to an explicitly chosen fresh home; it does not make the old home available again or infer process liveness. Retained-data acceptance remains pending root-owned tests and inspection of final reservation/outcome/receipt identities in addition to ordinary attempt-file hashes.

## Final pre-execution source acceptance

`C024_SOURCE_PROTOCOL_ACCEPTED`

The prior source identities remain pre-execution review history. Before freezing or executing tests, root added `validate_c024.py` to the frozen population and a concrete timeout-retention control. The control invokes the actual successor in an isolated synthetic workspace, with both subprocess entry points patched, and requires captured partial stdout/stderr, command identity, a terminal FAILED outcome and absence of a final receipt. It starts no compiler/native process. There are now twenty-five declared controls, with only the broken-symlink control eligible for an explicit unavailable-platform report.

Source review of the validator required complete artifact population equality, exact declared control names rather than a count alone, workspace/attempt confinement, and independent closure of the final reservation/outcome/receipt SHA identities. The final source performs those checks and additionally binds the pre-execution archive/review, all inherited C023 source identities, all current C023 durable evidence, relevant output directory shapes, completed concurrent winner, preserved body-failure data and recovery link. Its optional Git and independent-review checks are read-only. It does not invoke a recorder, compiler or native module.

The final reviewed source identities are:

| Source | SHA-256 |
| --- | --- |
| `scripts/campaign_entry.py` | `07f8b30e9d89b212174ac719d014ea6c23bb9d8d0db2f1547d2ee0838c9ef0d1` |
| `scripts/record_c024.py` | `ddf5abeb8cbb2128ebd73b55e4499164677a787d1b23e1343fb3e7b6a2619da5` |
| `scripts/validate_c024.py` | `361af343a593c43d611f67109d82337adcaee853a345f19fe635cf1c2223be57` |
| `tests/campaign_entry.py` | `3593b0c5b095824148bcdddb9ade619a1ad246e45e9b48767b202ff35753060b` |
| `docs/development/C024/EXPERIMENT.md` | `60dd098f999add2694a1f4b9e290262365da9ff87639b5104f041b68b8611971` |

These exact bytes are accepted for root-owned source-frozen qualification. The reviewer has executed no tests or campaign script. Retained-data acceptance is pending. Existing C023 records, quiet thresholds and performance conclusions remain unchanged.

## Independent retained-data acceptance

`C024_INDEPENDENT_RETAINED_REVIEW_PASS`

Root executed the qualification once. Independent standard-library reads confirm twenty-four passed controls and one explicitly unexecuted broken-symlink control because Windows privileges were unavailable. No security setting was changed. The complete controls output agrees with the captured log and command receipt. Directory-form refusal fixtures remain directories, no broken symlink was created, and concrete early refusal left the prior receipt unchanged with no forbidden artifact allocation.

The independent review binds six frozen source/review identities and all archived copies, the exact seventy-six-file attempt population, all 172 unchanged C023 frozen source identities and all thirty-three C023 durable evidence files. It separately closes the final reservation token/home, PUBLISHED outcome and exact validation receipt SHA. These checks bind 286 distinct immutable identities, including root's actual completed-recorder refusal receipt and log. The real completed recorder exits1 with the early existing-receipt reason; the retained attempt population and final receipt identities remain those of the accepted qualification. Root additionally reports byte/population snapshots unchanged across that command.

The retained fixture inspection confirms single publication, receipt arrival and publication collision preservation, ownership-change refusal, synchronization/partial-publication closure, exact preserved failed-body bytes, valid fresh recovery linkage and absent refused destinations, malformed metadata rejection, abandoned-process closure, the single concurrent winner, and concrete timeout output/command/FAILED-without-receipt retention. The source-frozen live concurrency control required the losing process to refuse while the winner remained alive without a final receipt. This supplies an actual cooperative reservation witness; it is not a claim of exclusion against uncooperative writers or crash-atomic publication.

The initial inline read-only reviewer referenced nonexistent C023 field `completed_timing_pairs` and stopped before receipt publication. The actual frozen field is `completed_pairs`, whose value remains0. Its archived source, failure log and status are retained in `evidence/independent-reader-01`. The corrected archived reader differs only in that field access; its unchanged zero-pair criterion and successful receipt are separately bound by a run receipt. A tool-wrapper syntax failure before that reader made no shell call. No producing source/data, control criterion, qualifier/test population or native execution changed, and no producing rerun followed either issue.

| Retained identity | SHA-256 |
| --- | --- |
| Qualification validation | `6fd30d862d3e3b8452c8cb0b29a950d72868efc70fef56b9ad434fa15ca0f183` |
| Independent receipt | `b37cf8a502da8e4715d036dd43e22e5958fee328b213311d6fc1c260a3a8d6e2` |
| Actual completed-recorder refusal log | `eaffdacc0d3e00336ee269a5ec9976e51addef2af7c16702a9d1d61ed154fa56` |
| Preserved read-only failure log | `e640c9a8dbfba452fe2b56de3fa1eb51cb5801326bdcf8d389331bddeca02405` |
| Corrected read-only reader | `7957fbbbbe986d5ebdfc3b4b78c1646ca54322fbdc0aa248dcab7bc91b37b304` |
| Read-only review run receipt | `d254f689511d73d55f0d9f8f8a9e669e52dfff85d1989d2b643e69c205a89c83` |

C024 closes the early-entry qualification prerequisite. It starts no compiler/native cost body and establishes no timing or performance benefit. C023 remains INCONCLUSIVE_QUIET with zero completed timing processes/pairs; defaults, frontend/pin/ABI/backends and KEEL remain unchanged. Broad-roadmap completion and future quiet admission remain separate unfinished work.
