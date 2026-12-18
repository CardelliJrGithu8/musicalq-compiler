# C094 actual pre-lock failure review

Status: C094_ACTUAL_PRELOCK_FAILURE_REVIEWED

Campaign status: FAILED. Target host processes created:0. Target DSP children created:0. Parser results:0. DSP responses compared:0. No C094 finite runtime profile or completed Legacy18 cell is qualified. The three new pure launcher seam controls completed in their separate bounded Python child; their result does not qualify the later native campaign.

This reviewer inspected retained source, environments, raw streams, process records and postchecks using ordinary file reads, SHA-256 and own stdlib parsing. No project import/function, transport constructor, environment probe, model, campaign, test, compiler, host/DSP or Git command was executed by the reviewer. Original frozen sources and raw records were not changed. The only new artifact written by this reviewer is this additive failure review.

## Physical evidence bindings

| Artifact | SHA-256 |
|---|---|
| PD94/SOURCE_FREEZE_01.json |2ae94f1a50cc918e128949d588795853a25d4d78c32b7aa86af861499f51ae58|
| PD94/SOURCE_REVIEW_01.md |d833deeb78e05fd8c6fccd4e212e28b25c740b9407215564b2ea024c1acbcdad|
| scripts/c094_validate.py |fefb5e8ead8b5edab57cdadf8574950842e77a307c0cd4ae3870aa4cc00b0dec|
| scripts/c094_native_launcher.py |8405d7a4143dcdd448ae767c71f71e6b5e77b2be3f542eb988bb33e223c74254|
| scripts/c094_launcher_controls.py |77429b98917ec3a43a5826e561eef5c3476181e29ee93b884e29b68c93eacaea|
| H94/controls/RECEIPT_01.json |1d65811954bb4bcf2f39103e03eb0e621a86fbe69bce43cbe86747ce102b674b|
| H94/controls-command.invocation.json |9fd774886194660c56301000df09c7f19afd4bf44ab2afe2f31b2ae2fb201c3f|
| H94/controls-command.result.json |45900710242018bbeca72f9c645847dd1f915580e8bb136b5274e0e8633b2fc5|
| H94/HELD_PLAN_RECHECK_01.json |62fe2383eb8ea6ecc910748b882d92c0d38cc21a173d10acbb842c3a0b2bca89|
| H94/USAGE_CONTEXT_01.json |239c94d3999b3c2cf6113ee8c7db0ab7f2567cd998a054e844edb4ef2073e65d|
| A94/native-command.invocation.json |e4e509be6690c46db1d1cf46384a648a4dc06700599c815f4900880b4778c2ff|
| A94/native-command.result.json |dfc62126d71d2bd05accec5cc19735ddbd0669a0151f3e705a3589d76f65f449|
| A94/native-command.stderr |1bd77dfcf7257b9d213a70fff7b4a32818678c3dee6879950069b6d759c8a967|
| A94/native-command.stdout,0 bytes |e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855|
| A94/metadata/FAILED_01.json |0306431d3c9dc01224d275ef35ab7737c5cbd4fcce97539fddd5b449e4317f14|
| H94/NATIVE_CHILD_FAILED_01.json |bd7c43f59d37c21211ea350549dafeaa4c833ca6a055a0e5d6a94beddf6c0e90|
| H94/NATIVE_CHILD_POSTCHECK_01.json |893a6a9635e48e473c0083964478a3b94f0e5e49de92a1c23877062942c95e12|
| H94/VALIDATE_FAILED_01.json |54725c11b48ed912e1a10fd8ff88b09c3a02837239c6f13a3c261d2cc4831e80|
| H94/VALIDATE_POSTCHECK_01.json |537d3b79306e0b8a36fee988e2253c6dd6cc5e9167d9ad873f2ce2d29a15f2c1|

The three current production/control sources still match their frozen identities. H94/ROOT_EXECUTION_01.json, SHA `ca1d4bd0d1150654c5919738c73455fe9fed05160cc0d40cb743d0b744a21055`, is a planned-invocation declaration, not an independent actual exit observation. Actual process facts below come from the retained command results and tracebacks. The old C086 raw zero-DSP fields alone are not used to prove the absence of target execution.

## Actual execution boundary and cleanup

The controls Python command PID41152 was created/assigned/resumed, exited0, retained77 stdout bytes and empty stderr, and recorded verified cleanup, no close errors, no timeout and no overflow. Its receipt contains exactly the three accepted seam labels, action_error null and zero actual host/DSP/model/capture counts. This reviewer authored those controls; root's independent control-source review is their source authority, and no new independent correctness claim is inferred from the reviewer's authorship.

The native Python command PID36084 was created/assigned/resumed and exited1. It retained empty stdout and718 stderr bytes. Elapsed time was8.9280635 seconds; cleanup was verified with no errors or handle-close errors, no timeout and no overflow. Its direct launch gate recorded ordinary permission true, fixed reset1793293898, actual context age56 seconds and no percentage floor. The outer Job reported zero active processes at primary exit, peak committed memory28463104 bytes and total_processes3. The controls Job reported total_processes2. These aggregate totals are retained facts; this review does not assign identities to otherwise unrecorded transient processes or equate those totals with host/DSP counts.

The native partial report has no completed job, no input-lock proof, no initial/final locked proof and null execution/subset durations. Both creation counters are0; unreturned_child_work_may_be_unknown is false. Its only execution error is at stage `outer-input-locks`: entering C051 `locked_inputs` constructs `_WinChild`, whose first architecture guard raises `OSError('C051 transport requires Windows AMD64')`. The failure precedes the constructor's WinDLL initialization, the loop opening input handles, every target host-child construction and every parser/DSP invocation. The exact A94 parser and DSP directories are empty. The metadata directory contains only the1691-byte pinned FAILED_01 record. These source-order and physical facts establish zero target host/DSP children, rather than relying merely on a counter label.

## Cause and limits of diagnosis

The unchanged C051 transport source is21721 bytes, SHA `69821991acd62f05d4f610fa4afa9087ec10deee5403bf79af381e5ec45208e9`. Its guard requires Windows,8-byte pointers and `platform.machine().lower()` equal amd64 or x86_64. The actual native-parent invocation environment has exactly SystemRoot, PATH, TEMP and TMP; PROCESSOR_ARCHITECTURE and PROCESSOR_ARCHITEW6432 are absent.

Current Python3.13 `C:\Python313\Lib\platform.py` is48799 bytes, SHA `e398f1c9a6581395534242c9d256997ba8921602bb50f21d63ea5999cd800482`. Its machine() calls uname(); on Windows that uses `_get_machine_win32`, trying WMI first and falling back to those two environment variables. The source and missing environment explain the architecture-identification integration defect. The failed process did not retain its exact returned machine string or the WMI branch result, so neither is asserted as a captured observation. The held Python executable is independently a PE AMD64 image, machine0x8664, with accepted SHA `7d96a4ed35d6e596cd9dd8933feafc66349cc21f75be3b15c89fd336e50140c1`. A fixed compatible child environment must be justified by actual architecture evidence, not by retargeting platform/transport globals.

The three pure seam controls did not construct C051 or qualify this environment boundary. Their pass is therefore compatible with the native setup failure. The actual failure does not show an emitter, linked-image, fixture or DSP semantic defect, because none was run here.

## Independent postchecks and resource truth

Both native-child and outer postchecks retain the action failure and an empty independent error list. Their source checks report709 current bindings/nine tools and fresh complete C093 preservation84 files/8901814 bytes. No old campaign was replayed. Their actual usage postchecks have ages63 and72 seconds, ordinary permission true, reset1793293898, matching immutable context hash and no percentage threshold.

The outer final resource sample records free C105342197760 against required97715328957 and D985316851712 against4294967296; available physical RAM45210685440 and commit49779830784. Current output883951/16777216 bytes and temporary0/1048576; all nested stream-error lists and inherited resource errors are empty. Git growth31068459/33554432 remains within its held cap. The native-child sample also passes. These are retained actual samples from the failed attempt, not fresh permission to execute again. This reviewer inspected their authenticated raw records without replaying source/resource helpers or rescanning historical payloads.

## Minimal successor recommendation

Keep every original frozen source, review, failed record, empty capture namespace and retained control result unchanged. Do not retry the original producing command. A separately authored/reviewed successor can preserve the same immutable plan and original capture paths because no target child or raw target capture existed. Before adopting those paths, it must require exact existing A94 parser/dsp emptiness and sole metadata FAILED_01 identity, charge retained failure bytes, and use new exclusive attempt/postcheck/failure names. Every future raw capture must still use exclusive creation; no unknown old output may be adopted or overwritten.

The narrow environment correction is to add a fixed PROCESSOR_ARCHITECTURE=AMD64 only to the containing native Python child environment after authenticating actual AMD64 operation. Keep the plan's exact host argv and minimal native child environment, C051/C078 definitions, reader, images and fixture pairs unchanged. Use a new failure marker such as FAILED_02 and fresh recovery journals, extended source authority, unchanged shared16MiB/1MiB caps/holds and new actual source/usage/resource gates. Reuse the already completed three seam controls by their accepted immutable result rather than rerunning them. Do not rerun absent-output plan construction against an existing A94 root; retain and join its original admitted plan/recheck instead.

This recommendation is a minimal additive recovery design, not acceptance of an unauthored successor or runtime execution authority. The successor's source/freeze and eventual actual process data require independent review. C094 remains a failed zero-target-execution attempt with its three separate seam-control results retained.
