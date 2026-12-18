# C094 actual native process review

Status: C094_ACTUAL_NATIVE_PROCESS_DATA_ACCEPTED

Findings: none.

This review accepts the retained process, plan, capture, lock, containment, deadline, usage and resource evidence of completed root session 84206, exit 0, terminal chunk `df0071`. It does not run or replay a campaign. The reviewer used independent standard-library file/JSON/hash inspection and source reading, without importing or invoking project helpers, the reader, models, compiler, linker, host, DSP or Git CLI.

The reviewer authored the C093 literal fixture producer and C094 seam-control source, and previously reviewed recovery source. Those are disclosed dependencies, not independently authored numerical evidence in this report. The reviewer did not author the production launcher or root wrappers. The separate actual word review below supplies independent literal-stream and endpoint corroboration; root independently reviewed the control source.

## Accepted records

Paths below are relative to the MusicalQCompiler repository; all retained bound records use absolute physical paths.

| Record | SHA-256 |
| --- | --- |
| `artifacts/checkpoint-C094-01/RECEIPT_03.json` | `f01eda01f5770f87507d75210e4e7db7e02e4f22e1e36a2d25c9a7a3c6325b3b` |
| `artifacts/checkpoint-C094-01/NATIVE_CHILD_RECEIPT_02.json` | `aae0d4f3a0bd1e438feebe32452a47f7a7951482f67683e7303f24f2b96738b3` |
| `artifacts/development-C094/recovery-02/NATIVE_CHILD_POSTCHECK_02.json` | `2e1689c1724430d49d06c364772b06c2c7de535300f76094fc81aab19cc4333e` |
| `artifacts/development-C094/recovery-03/VALIDATE_POSTCHECK_03.json` | `d7c58c1535bf31688838542011ee0d19978aff5a938d48f667cf8ea8b4cbdcc8` |
| `artifacts/development-C094/recovery-03/ROOT_EXIT_03.json` | `c7af22c00022e02ab891ac8706aeb7be066b11d456929ecc504f241d0ee73ca0` |
| `artifacts/checkpoint-C093-01/offline/NATIVE_PLAN_01.json` | `2a5739d5267f4d194ed71d68f8f3fb3a3d3b388d927fd31a88aaa860db1ec5d2` |
| `docs/development/C094/recovery-03/SOURCE_FREEZE_03.json` | `eff0bbe52abc634ace68a1ae03bfb587cd64c17f528e76599e679031078546f2` |
| `docs/development/C094/recovery-03/SOURCE_REVIEW_03.md` | `e0ef2946bc72a608775d09c4e78865ad85a4b5b05ee61bd0fe5d50143d8f13b8` |
| `docs/development/C094/recovery-02/SOURCE_FREEZE_02.json` | `3829e8307c52c6f6d24baf4c86444f903b11499cbb591d2c824a90899c725cdc` |
| `docs/development/C094/recovery-02/SOURCE_REVIEW_02.md` | `3661b40fa7e6c5505b8e1f7c61a345465a1f0b831cd4082391412e1c55386143` |
| `docs/development/C094/ACTUAL_WORD_REVIEW_01.md` | `878a74168ba0a66755f2cda3f5d939682a180d80ea6c72519fe651942cdb2e01` |

The outer receipt has status `C094_LLVM_EVENT_NATIVE_INTAKE_RECOVERY_TESTS_PASS`; its child has status `C094_RECOVERY_NATIVE_CHILD_PASS`. Their campaign and actual-record-validation objects agree exactly. Every one of the outer receipt's 91 artifact hashes matches its physical file, and its artifact membership is exactly all 92 files in A94 excluding the outer receipt itself. The canonical artifact-map digest, using sorted keys and compact JSON separators, is `729ab9e197730f4198f0026194968952adca7fc9d73e951db75e9a9428cf022c`. This is a current artifact-map check, not a closed-tree seal.

## Plan, target processes and retained bytes

All 67 selected consumed-plan hashes match the current held files. Actual execution order exactly matches the five parser jobs followed by six DSP jobs. Each actual invocation, capture path, held input, expected status, inspection binding and completed-job entry joins the same plan role; no basename-only selection or replacement plan is used.

| Job | PID | Exit | Stdout bytes | Inner held inputs |
| --- | ---: | ---: | ---: | ---: |
| check-incoming | 700 | 0 | 48 | 2 |
| check-computed | 9532 | 0 | 48 | 2 |
| check-latched | 22340 | 0 | 48 | 2 |
| check-late-reserved0 | 32372 | 2 | 0 | 2 |
| check-extra-eof | 8844 | 2 | 0 | 2 |
| incoming-O0 | 36276 | 0 | 1,402,656 | 4 |
| incoming-O3 | 41212 | 0 | 1,402,656 | 4 |
| computed-O0 | 31848 | 0 | 1,402,656 | 4 |
| computed-O3 | 38892 | 0 | 1,402,656 | 4 |
| latched-O0 | 20276 | 0 | 1,402,656 | 4 |
| latched-O3 | 23940 | 0 | 1,402,656 | 4 |

All 11 PIDs are distinct positive integers. Every process record retains available stdout/stderr, exact observed and retained lengths and SHA-256, a result, no adapter error and no retention errors. All stderr streams are empty. The three successful parser captures are exactly the planned 48 bytes: `C072CHK\0` followed by the ten little-endian words `[1,1,42,4180,8349,30,27,1023,3,5]`. Both malformed-input parser cases have the intended exit 2 and empty stdout/stderr.

All six DSP stdout hashes equal their unchanged profile expected-stream hash: Incoming `d09399db69caa1904153610989173c6a85250e339383fda020f7a8eaf039d75b`, Computed `302da755aae6686bde158dd05b05c7460851814be3b1b0467e73e96780ae4318`, Latched `a733556d3092ab7164efdd1ed0517cb1f66cee3b26f01d13468ecdfe6a7f39fd`. O0 and O3 consume the same profile fixture. The unchanged C072 reader reports 42 calls, 350,658 compared record words, 30 requested frames and 27 finite event records per stream. Its `native_execution:false`, `runtime_evidence:false` and other origin fields remain unchanged; the enclosing actual process records supply runtime provenance.

The separately accepted actual word review independently parsed all 2,103,984 response words, including six headers, and the 252 record prefixes and before/after arrays. The conserved campaign totals are 252 requests, 180 requested frames, 60 successful frames and 162 finite event records; 2,103,948 record words exclude the six headers. This process review does not present a second independent source oracle.

## Locks, containment, deadlines and retention

The outer lock proof `metadata/outer-input-locks.json`, SHA `a60044057403a734c4966195f34827f8439293fec413230d68e78a146436e18c`, contains exactly the planned 15 files with matching physical sizes/hashes, `write_delete_denied:true` and `inheritable:false`. Each parser's two inner rows and each DSP job's four rows exactly equal the corresponding outer rows. Source ordering places the initial and final full guards inside the outer lock context; normal return after that context is evidence of normal lock closure. There is no separate OS handle-inventory claim.

All target launch records agree with their planned argv/cwd, `shell:false`, explicit inherited-handle count 3, suspended creation followed by assignment and resume, inner active-process limit 1 and kill-on-close. Child and cleanup durations are the held numeric values 5 and 2 seconds, allowing the transport's integer/float representation and excluding booleans. Each recorded child deadline is at most its parent deadline minus the two-second cleanup reserve. The aggregate deadline is common to all jobs; the DSP subset deadline is common to the six DSP jobs. Every target has `cleanup_verified:true`, no timeout, no output overflow and no errors.

The native aggregate elapsed value is 27.653831800000262 seconds within 90 seconds; the DSP subset is 15.369200600000113 seconds within 45 seconds. Their recorded deadline origins reconstruct the same final monotonic time. The final full guard and outcome persistence occur outside those execution windows as allowed by the reviewed source. No individual wall-clock duration absent from a target record is inferred, and these elapsed values are containment evidence, not realtime/performance qualification.

The outer command is the isolated Python invocation of unchanged recovery02 `--native-child`, using the recovery02 review, while outer recovery03 retains its own source authority and journals. `native-command-03.invocation.json` hashes to `7dd4b2ac8504d2f9ff7235ea7c69da1a7c1c90e85a49731a27a2ac031c9fd9ac`; its result hashes to `1ea03d714f8e0668c8f5b62ee726b66745cc9e2414a18f257058ae015cb6415e`. PID 20648 was assigned before resume, exited 0 in 68.47102559999985 seconds within 180 seconds, and retained 80 stdout bytes and zero stderr bytes. Cleanup is verified with no close errors, timeout or overflow. Its Job has zero active processes at primary exit and peak committed bytes 31,899,648, below the configured 4 GiB. The configured process cap is 16 active processes. `total_processes:25` is the Job lifetime count, not 25 simultaneous processes or an identification of 25 target hosts; only the 11 target PIDs above receive the actual target-process credit.

The old bounded-command helper's literal `generated_DSP_executions:0` is retained as a nontransitive legacy field, not used as grandchild runtime accounting. Successful campaign counts instead require the target records and all-word inspection: 11 confirmed host executions and six confirmed generated-DSP executions, separately from creation-observed counts. Neither prior failure receives target execution credit.

All 22 fast before/after proofs and both full proofs bind their actual retained source/resource/usage journals. Initial full proof SHA is `571a03c1eff4786e83503b69c7bde8dd965d144494d2bebc7a749082dff8f3d4`; final full proof SHA is `48947e4ba8b6a3f4337689fd572f8d678de4be891452dd34356dac869f94cc93`. The outcome hash is `2a4e4fa891e0fa437bc42632756af047c88686a20c91f6addf3618fc521396ce`; its JSON equals the returned campaign excluding its own subsequently added binding. Independently summing charged metadata, all process JSON and parser raw bytes gives 96,497 bytes, including the 5,718-byte outcome, below 1 MiB. The before-outcome total is exactly the recorded 90,779 bytes.

## Source, preserved failures, usage and resources

All 763 current source SHA bindings and nine tool hashes physically match. Recovery03 contains all 749 recovery02 source expectations unchanged; recovery02 contains all 709 original expectations unchanged. The 23 optional-configuration presence/hash obligations and four exact source-file namespaces match. The 50 original preserved-file hashes and 14 recovery02 intake-failure hashes remain exact. Actual source journals additionally record the reviewed full inherited history/C093 seal checks; this review does not duplicate the historical payload campaign.

The original architecture/environment failure and recovery02 malformed-usage intake failure remain preserved and uncredited. Their independent review bindings are `FAILURE_REVIEW_01.md` SHA `f73e45352ff47b7848270813a8b073489d0017a3f9e053a788c381e403ef9022` and `recovery-02/INTAKE_FAILURE_REVIEW_02.md` SHA `700b9bc3f09c4650982e3d157333b4c0c7962a873dbc815c83bf578e0f69cb86`. The already completed three offline seam controls remain bound by receipt SHA `1d65811954bb4bcf2f39103e03eb0e621a86fbe69bce43cbe86747ce102b674b`; they were not replayed. Root's independent control-source authority is retained.

The successful actual architecture record reports native-system API value 9, eight-byte Python pointers and explicit child `PROCESSOR_ARCHITECTURE=AMD64`. This corrects the inherited environment boundary without bypassing it. It is API metadata, subject to the documented emulation caveat, not physical CPU or ISA inventory.

All inspected usage gates bind exactly `recovery-03/USAGE_CONTEXT_01.json`, SHA `ed61c49317865bb7daec32e19a6c77d29d488b61a3bc87deddd5bc93d170b413`. The nested actual observation is 1792728727 (04:12:07 UTC), reset 1793293898, with top-level permission and the raw usage-tool permission both true and raw primary reset agreeing. The 51 inspected launch/gate/postcheck observations have exactly reconstructed ages 28 through 107 seconds, within 300. The inner final postcheck age is 93; outer final age is 107. No remaining-account percentage floor is imposed or inferred.

Both final postchecks have null action error and empty error lists. All inherited resource journal error lists are empty, without altered holds or caps. The outer final output total is 11,130,911 of 16,777,216 bytes and T94 is empty within 1 MiB; all recovery operational sources remain charged. Its retained actual free C is 138,481,467,392 bytes versus required 97,715,328,957, and free D is 981,295,632,384 versus 4,294,967,296. Available physical memory is 43,154,153,472 versus the 8 GiB criterion; available commit is 46,830,002,176 versus 4 GiB. Git's retained baseline is 146,970,262 bytes, actual 178,038,721, growth 31,068,459 within 33,554,432. Those are the phase's actual observations, not new post-review measurements or OS disk quotas. Existing containment, soft polled file/disk limits and all inherited resource holds retain their reviewed limits.

## Qualification limit

The evidence supports this finite C094 native campaign and its six event-enabled LLVM DLL roles, with all ten named APIs exercised by the fixed fixtures. Combined with the retained ordinary/native finite profiles, the documented progression is 18 selected finite runtime profiles and zero completed full Legacy18 cells. It supplies no expanded full-module authority, external-alias safety, installation/adoption, physical CPU feature, DAW/audio quality, realtime or performance qualification. No new compile, link, model call, fixture production, control replay, old campaign replay, or push is credited. This is actual process/data acceptance, not checkpoint/final repository acceptance or a closed-root seal.
