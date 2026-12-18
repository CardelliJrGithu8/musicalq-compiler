# C095 actual failed-process evidence review

Status: C095_ACTUAL_FAILURE_PROCESS_DATA_ACCEPTED

Findings: no additional process, capture, work-accounting, preservation or postcheck discrepancy. **C095 remains FAILED.** This accepts retained failure evidence, not the modeled campaign or a semantic failure diagnosis.

Root reported session 90248 exit 1, terminal chunk `bdb2f9`. Independently retained command data confirms one isolated model Python child, exit 1 and verified cleanup. Review used own standard-library file/JSON/byte/hash inspection and source reading only. No project function/module, VM, witness, model, campaign, compiler/linker/disassembler, native host/DSP or Git CLI was invoked or replayed.

## Physical command and adverse prefix

All six current A95 files were inspected and hashed; together they contain 625,115 bytes. No successful outer/model receipt, positive profile report or control report exists.

| A95-relative file | Bytes | SHA-256 |
| --- | ---: | --- |
| `semantics-command.invocation.json` |53,022|`aaf5a0a722d833ae2713300b0877bb04937f59d9f0415ceb457755b30bdb3796`|
| `semantics-command.result.json` |42,058|`0d9a51acdcf2ac06570677fbb5d17ceccfe5d50cdff3a4c1f3b09f3284ea76a6`|
| `semantics-command.stdout` |0|`e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`|
| `semantics-command.stderr` |691|`acfb1e29b5a9ee34e1a09ee6dbbae9faf32fb4b4ec9fb17ef4123a4a7347a62f`|
| `semantics/FAILURE_WORK_01.json` |1,419|`72bc797eba9aa15ed21994ea78ed3963be62f637dc97c7a4c821648b975f0d87`|
| `semantics/FAILED_01.json` |527,925|`15539c51db2ddea65797c75648aa3b8e35aedbc231be69692e86865666c92a9a`|

The exact invocation is the pinned Python executable with `-I -E -B`, current `scripts/c095_validate.py --model-child`, the actual H95 usage-context path and integrated-review SHA `81f04ddf4956becdfaeccfa8ff358951ae7e5576be95cf46261806cff7085bee`. Its working directory is P; explicit environment has SystemRoot/PATH, T95 for TEMP/TMP and PROCESSOR_ARCHITECTURE=AMD64. No compiler/toolchain or native target command is substituted.

PID 7740 was created, assigned before resume and resumed. The returned exit code is 1 after 16.94758499999807 seconds, within the 180-second bound. `timed_out:false`, `stdio_overflow:false`, command-layer `error:null` and empty handle-close errors distinguish a normally observed nonzero primary exit from a containment/transport failure. Observed and captured stdio agree exactly at 691 bytes. Stderr retains the actual child RuntimeError traceback; stdout is empty.

Cleanup is verified with empty errors, no termination request required and zero active processes at primary exit. Job lifetime total is 2 and peak committed bytes 28,864,512, below configured 4 GiB; lifetime process count is not a claim about concurrent processes or target DSP children. The unchanged Job has 16-active-process containment. No native host/DSP process, generated code entry or native capture job is credited by this model-only path; that conclusion does not rely solely on the helper's documentary zero-DSP field.

The 1,419-byte compact adverse-work record was saved before the larger trace file. It exactly equals the common failure fields in the full record, excluding the full record's call/list fields. Both identify first baseline Incoming O0 and actual work 3 calls / 5,412 instructions, with `instruction_work_exact:true`, no positive or negative completed reports, and last completed profile budget 0/0. The latter is a completed-profile lower bound, not an assertion that the failed attempt did no work.

## Conserved actual call prefix

| Actual case | Status | Local instructions | Cumulative calls/instructions | Memory observations | Normalization observations | Actual audio stores |
| --- | ---: | ---: | --- | ---: | ---: | ---: |
| event-64 |0|2,556|1 /2,556|1,402|128|64|
| event-63 |0|2,530|2 /5,086|1,387|127|63|
| late-index-64 |4|326|3 /5,412|122|42|0|

Each call record identifies `aud_process_events`, the expected case/argument length, admitted/returned true, no engine exception, actual-effects-only evidence and no runtime-DSP authority. Prior budgets and resulting cumulative counters join exactly. Memory-event local steps are ordered and bounded by their call's instruction count; retained widths/raw values remain within the declared1/4/8/16-byte representation and 32,768-event limit. All three calls remain within 500,000 instructions/call and the 5M campaign budget. No allowance is reset or zero work inferred for the failed profile.

The first two raw traces contain exactly 64 and 63 ordered width4 positive-zero stores at the corresponding output positions. This process/work review does not independently accept their complete completion/state/FP oracle or authorize numerical reuse; the separate semantic retained-data review must do that. They are 127 observed modeled output stores in a failed profile, not a completed C095 profile or native frames. The capacity 65 case, five later baseline roles and all twelve mutant probes were not reached.

The third raw call has no external writes, no writes overlapping its48-byte private context, no mode events, 42 normalization entries, and caller/end MXCSR 7f80. Its recorded status is 4. The retained traceback points to the combined witness predicate requiring no mode, normalization or private-body effects, reason `late-invalid before private state and FP`. The nonempty normalization array is sufficient to make that recorded conjunction false. **This report does not classify those SETcc observations as DSP-body normalization, prove a processor/emitter fault, or independently settle the semantic diagnosis.** Recorded field names alone do not supply that classification. Complete caller-mode words also agree on the earlier two calls, 1fa5 and 9fc0.

The per-call trace digests are retained bindings produced by the held engine. Their algorithm also includes instruction/register observations, so this review does not claim to reproduce them by hashing the memory-event list alone. Physical failure-file hashes bind the complete retained call records without replaying instructions.

## Source, usage and resource postchecks

| H95 / PD95 record | SHA-256 |
| --- | --- |
| H95 `VALIDATE_ATTEMPT_01.json` |`46ef4bf427f773ea9d6bed8a486d5e702a302d0a04e5e0bc7a7551c0cbecfb85`|
| H95 `USAGE_CONTEXT_01.json` |`d6498b0e1563472d069c430edc7992afdee45eac8546786a3f9ab6a6cb1495b5`|
| H95 `gate-incoming-O0.json` |`6836a19b81339f62e4071e9c71c662514a120a7c9231268b5aa9f1808c3e83a4`|
| H95 `MODEL_CHILD_POSTCHECK_01.json` |`89b0165036ed06bfa3521bb04f73aef4597aaccb404ea249db90e463747c9a98`|
| H95 `VALIDATE_POSTCHECK_01.json` |`6d0c86c54484eba162824af7e7f1a0187fcda72852b660828c7daaf4d264de6e`|
| H95 `VALIDATE_FAILED_01.json` |`734c7423e67b9cec40708c0c8743abc039d0c32ea862cd4783c535e014334fcd`|
| PD95 `SOURCE_FREEZE_01.json` |`579cb3118ba323790078aacaaaff671ac2fd32d7a501a15bc589459c79fe5228`|
| PD95 `SOURCE_REVIEW_01.md` |`81f04ddf4956becdfaeccfa8ff358951ae7e5576be95cf46261806cff7085bee`|

Attempt bindings physically match runner dead62, witness d74ef, source freeze, independent integrated acceptance and actual context. All 205 added frozen source/evidence hashes still match, including conserved C094 files; current runner/witness/unchanged engine identity matches. The inherited nine-tool,14/16/28/60 namespace and23 optional-configuration maps remain identical. Both actual final source journals report 968 sources/nine tools, full-history checks and exact C094 seal 201 files / 11,358,978 bytes. This reviewer did not duplicate older history/SDK payload campaigns.

The child postcheck intentionally retains its witness action error; the parent postcheck intentionally retains the bounded-command nonzero-exit error. Both have **empty independent postcheck error lists**, with source, usage and resource results retained. They are not null-action-error success postchecks. The outer failure has no postcheck errors and explicitly denies unchanged retry. No success receipt or profile/control credit was synthesized after the failure.

The immutable usage context has actual observed_at 1792731385, nested reset 1793293898, expected reset agreeing, and top/raw-tool ordinary permission true. The raw primary reset agrees. Inspected invocation/launch/per-role/postcheck ages are 20,20,26,27,35,45 seconds, with exact checked-time arithmetic and all within 300 seconds. No remaining-account percentage floor applies. These are the phase's actual observations, not a new live permission sample.

All inherited resource error lists in the inspected before/poll/per-role/final records are empty. Child-final output is 1,287,194 bytes; parent-final output 1,384,780 of 33,554,432. T95 is empty within 1 MiB. The parent-final retained actual free C is 135,441,068,032 versus required 97,749,931,965; D 974,876,585,984 versus 4 GiB. Available physical memory 46,758,338,560 exceeds 8 GiB, and commit 50,338,320,384 exceeds 4 GiB. Git baseline 146,970,262, actual 178,305,343 and growth 31,335,081 remain within 33,554,432. Existing holds/caps remain unchanged; polled file/disk observations are not OS quotas or a post-review resource guarantee.

## Boundary and next evidence

This is failure-process/data acceptance only. C095 has zero completed profiles and zero completed causal controls; the planned 24/762/12/36 campaign is not passed. It adds no native/runtime profile, generated-DSP execution, realtime/performance, all-module, alias-safety or complete Legacy18 credit. Existing native coverage remains eighteen selected finite profiles and zero complete cells.

Any additive successor must preserve this source/attempt/failure prefix and use separately reviewed semantics and explicit retained-case authority; this process report alone does not authorize replay avoidance or relabel the failed campaign. The reviewer independently reviewed C095 runner/integration but authored neither its runner nor witness; the witness/held-engine author overlap remains disclosed. Earlier C093 fixture/C094 control authorship is inherited background, not new independent oracle authority. No C094 closed-root or C095 frozen source was changed, and this report is not a final checkpoint or closed-root seal.
