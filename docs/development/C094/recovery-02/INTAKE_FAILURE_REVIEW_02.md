# C094 recovery02 actual intake failure

Status: C094_RECOVERY_INTAKE_FAILURE_REVIEWED

The recovery02 attempt is FAILED before any bounded helper child, native Python child, target parser or DSP child. No architecture check, target lock/capture operation, control replay, model or native campaign was reached. The caller's malformed usage input was refused by the unchanged schema gate. No target runtime evidence is credited and no original file is repaired or overwritten by this review.

The reviewer inspected sources, retained JSON, directory membership and physical hashes using own stdlib only. No project import/function, usage checker, transport constructor, model, test, host/DSP, compiler or Git command was executed. This additive review is the only artifact written by the reviewer for this task.

| Bound artifact | SHA-256 |
|---|---|
| scripts/c094_validate_02.py |074e22dca090ae9b17848fb4b10c0b2a51ac5683105cefcebc4be9f7b6472d1b|
| scripts/c094_native_launcher_02.py |405e2d1c7f473530d53477f53abb4946200d40afcf5cbd6964f3947132bfe030|
| RPD/SOURCE_FREEZE_02.json |3829e8307c52c6f6d24baf4c86444f903b11499cbb591d2c824a90899c725cdc|
| RPD/SOURCE_REVIEW_02.md |3661b40fa7e6c5505b8e1f7c61a345465a1f0b831cd4082391412e1c55386143|
| RH/VALIDATE_ATTEMPT_02.json |42501b880e764d2b41ad9a9bba0fa8050619f03abc7e1a273e41f64e73610071|
| RH/VALIDATE_FAILED_02.json |e3ccec2e85e991d7752ba3d7e33479bea01dcf33109b7baaf665ce8661d4d0cb|
| RH/VALIDATE_POSTCHECK_02.json |298e1e3ec7a0ae37be70a534319e628d3cf277503eecf73a12c23d88b5895eff|
| RH/USAGE_CONTEXT_03.json, actual attempted input |ad937d277bdd05c3ee5e8d0e161a8c9ab39e4d206bc0710778e3d69ce5a22882|
| RH/USAGE_CONTEXT_02.json, separate unconsumed malformed context |d9d9088246e187fcc598f55d034e69a0ad8a9c47f1d52517b184aa9f90eba186|

RH and RPD mean the C094 recovery-02 artifact/docs directories. The attempt record binds the actual supplied `_03` context, both source definitions, accepted freeze and accepted review. The two definitions still match their exact749-source freeze entries.

## Actual cause and reached boundary

The action traceback stops at wrapper main's first `usage.check()`, line232, then the held C083 `Usage.check` integer-clock/reset predicate. The supplied context has top-level `observed_at` and `expected_reset` but no `usage` dictionary. Required shape is `usage:{observed_at:integer,reset:integer}`. Adding only a top-level reset would not satisfy it. Both retained `_02` and `_03` contexts have the same shape defect; only `_03` was supplied to this recorded attempt.

Top-level ordinary permission and the raw actual tool's ordinaryUsageAllowed are true, and their declared primary reset matches1793293898. Nevertheless, no complete immutable actual usage snapshot passed admission and no age/window eligibility was established. This was a schema/input placement failure, not a percentage threshold, actual account-permission refusal, architecture re-failure or DSP defect.

Source order places the architecture check, resource preflight, exact-A check and bounded helper invocation after that failed usage call. There is no `A94/native-command-02.invocation.json`, no recovery02 native-child postcheck and no NATIVE_CHILD_RECEIPT_02. All five original A94 files match the exact preserved_A_files hashes. Parser/dsp directories remain empty and metadata still contains only original FAILED_01. No FAILED_02 native metadata or target capture was produced. The original three-control receipt is reused evidence and was not rerun.

## Truthful independent postchecks

The postcheck retains action_error and exactly one independent error, check=`usage`, repeating the same missing nested-field refusal. It does not claim errors[] or overall pass. Independent source/history and resources did complete:749 current source bindings, nine tools, all50 preserved C094 files, full_history true, offline_control_replays0 and old_campaign_replays0. No historical campaign was replayed by this review or the recorded attempt.

The retained resource sample has errors[] and zero added capacity. Shared output1224400/16777216 bytes is within the original cap. Free C104618868736 exceeds97715328957, and D984379133952 exceeds4294967296. Available physical RAM44752564224 exceeds8589934592 and commit48531296256 exceeds4294967296. Git growth31068459/33554432 remains within the unchanged cap. These are the attempt's preserved observations, not a new eligibility sample or authority to retry.

## Minimal additive continuation

Preserve both bad contexts, attempt, failed/postcheck records and every frozen source. Do not rerun recovery02 main. A separately reviewed thin03 wrapper can normally initialize the unchanged recovery02 admission/source/resource APIs, bind this closed failure evidence and its own source authority, and validate a newly captured complete immutable usage context through the held Usage.check before writing its own attempt.

After new fresh source/resource/architecture/usage gates,03 may invoke the existing02 `--native-child` path directly with the exact accepted02 review. Its still-unused02 native guards/captures/receipt names and the fixed launcher can perform the first target campaign; outer03 journals and native-command03 must be new exclusive names. Do not replay controls, call02 main, regenerate fixtures, rebuild images, retarget old globals or weaken the usage schema. Both original16MiB output/1MiB temporary caps and every old hold remain unchanged; added source/journal bytes must be charged. Actual successor source/freeze review and later process/data acceptance remain necessary.

Independence: the reviewer authored neither production wrapper/launcher, but authored the earlier pure seam controls and C093 fixture source. Their independent source authorities remain the other reviewers' accepted records. This review accepts truthful failure retention and identifies the narrow input defect; it grants no native or numerical qualification.
