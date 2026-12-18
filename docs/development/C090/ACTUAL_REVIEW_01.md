# C090 independent actual-data review

Status: C090_ACTUAL_DATA_ACCEPTED

Findings: none in the completed retained campaign reviewed here. Root's actual invocation exited0; this accepts the finite interpreted semantics of `aud_query_events` and `aud_process_events` on the six fixed LLVM event objects. It does not grant all-ten-export semantics, a full Legacy18 cell, linked-image admission or native/DSP execution.

## Exact completed authority

- Outer receipt `A90/RECEIPT_01.json`: SHA256 `9a716ebdf6fd633b41d97bd4ce35b22fb0b8940fbf0375163d8daf1a1964b578`, status `C090_EVENT_SELECTED_SEMANTIC_TESTS_PASS`.
- Child receipt `A90/semantics/RECEIPT_01.json`: SHA256 `140c24016b17f6db603ea33a4d1ba8b187a19f35993d353cb89b9b3007223581`, status `C090_EVENT_SELECTED_SEMANTICS_PASS`.
- Frozen source `PD90/SOURCE_FREEZE_01.json`: SHA256 `af89fa0f692ffa9f1c68a4acf0a6453c504af522cf15fdbcca82d5369db601e6`.
- Integrated source review: SHA256 `7cf6cd688c5a364544006c2917be8c6e7dbd15384b909fabe0e9b0edaebab09f`.
- Actual input: SHA256 `2699859259453505c00acea86532f5b4ca3a9c52503de4557eb8181db7483de1`.
- Engine/witness/facts remain respectively `d03827bcd118f720b3a53b688840c61bb36e704840b1c8fef2dd9c2da0b114fe`, `34df8267db3521662b301c9931fecfad17be2827539f4b37f64d7a14b392709d`, `891c1c10acaf0efc527b5f18ca95c5235687986959baf910c743abaac5694084`.
- Root termination `H90/ROOT_EXIT_01.json`: SHA256 `affa73c373f06eb761d5eb941211b4326c805c313f38185f1393fbf7dfa1a876`, actual tool session59001/chunk86365b/exit0.
- Actual postcheck: SHA256 `8ee025136c94fa7f66021ce8889cc7e9f66b9760c4d8609a9b5dcc9e6307b56d`, action_error=null/errors=[].

The child map has exactly54 artifacts, 2,677,767 bytes: six positive reports and twelve changed-object/listing/structural/typed-diagnostic quartets. The child receipt is separately bound. The outer map has exactly59 artifacts, 2,738,260 bytes: those54, the child receipt and four command records. I checked complete membership and every SHA at both levels, with only each receipt excluding itself. No failure or overflow artifact is present. All thirteen child source/facts bindings physically match the accepted freeze.

## Observed roles, counters and coverage

| Original role | Calls | Instructions | Successful baseline frames | Visited/selected sites | Unvisited sites |
|---|---:|---:|---:|---:|---:|
| incoming-O0 | 24 | 4592 | 5 | 437/439 | 2 |
| incoming-O3 | 24 | 2274 | 5 | 216/225 | 9 |
| computed-O0 | 24 | 4562 | 5 | 431/433 | 2 |
| computed-O3 | 24 | 2253 | 5 | 239/247 | 8 |
| latched-O0 | 24 | 4596 | 5 | 445/447 | 2 |
| latched-O3 | 24 | 2269 | 5 | 215/224 | 9 |

The sequential prior/local/aggregate budgets conserve144 baseline calls and20,546 instructions, followed by twelve one-call probes and7,233 instructions:156 calls/27,779 instructions total. All baseline witness counts, source/object/listing identities and exact24-case order match their frozen roles. Thirty frames is the baseline successful-frame count; it is not a count of all work executed inside changed-object probes.

Selected-function site accounting is1,983 actually visited sites out of2,015 selected sites, with32 explicitly unvisited, counted per object. I checked each coverage set against retained original listing offsets and accepted function ranges, its exact complement and the witness's visited set. Memory/mode PCs belong to the selected ranges. The other eight exports remain explicitly unexercised for every role. The older4,895 structurally decoded rows and60 function ranges are not relabeled as semantically exercised coverage.

## Independent retained-trace checks

Using only recorded data and own stdlib byte/JSON readers, I expanded the trace region dictionary, verified every stored memory-trace SHA and checked10,023 memory observations across baseline and control reports. An independent per-call byte ledger checked recorded reads against initialized/previously written bytes, including exact COFF literal vectors, physical stack/caller slots and raw external memory. It reproduced the retained final public/audio/query images and the six late-invalid before/after hashes. This processes retained observations; it does not interpret instructions, replay program control flow or call a project model.

All144 baseline requests retain the expected status precedence and raw outcomes. Per role the24 requests comprise9 event queries and15 event process requests, with status counts0=5,1=9,2=2,3=3,4=5. The two successful query requests write the exact five-word20-byte descriptor and preserve tails. All zero/rejected cases preserve external bytes, report/audio poison and full caller mode, and show no private capture/FP phase or forbidden event-payload read.

The two nonempty positive cases per role expose120 separate width4 private capture stores,40 exact deferred state commits,30 width4 positive-zero audio stores and60 ordered event-parameter stores across all six baselines. The raw timeline is P/Q/Q/R with duplicate frame0 updates; Incoming first flags1 versus Computed3 and Latched incoming acknowledgement0/P/Q/Q all match the source literals. One-frame results and final four-frame public reports are both retained; zero audio alone does not establish this result.

I independently checked address/width ownership, caller-slot values, complete offset/index preflight before any payload or parameter write, exact payload width/base, exact parameter list order and boundary timing, four captures before the exact scalar deferred commits and audio, and final public state/report publication after final audio. Initial private zero state copy-in remains separate from later commits. Computed O3 pair/tail traces and O3 width16 public report copies are handled at their actual sites/widths. Guard/slack intervals receive no callee accesses or writes; complete readonly event data and unrequested output/query tails remain consistent.

Each role recorded12 actual mode events across its four-frame and one-frame positive requests. This is an observed count, not a relaxed source gate or a requirement imposed after results. Captures/commits/audio use9fc0. Payload/application and final public publication use caller mode; publication follows the last caller-mode load. The entire caller word restores, including the differing1fa5 and matching9fc0 cases. Event order is checked by dynamic step, not static instruction-address order.

## Twelve causal changed-object refusals

| Role | Intended control | Actual probe instructions |
|---|---|---:|
| incoming-O0 | incoming-first-root | 498 |
| incoming-O0 | late-invalid-index | 991 |
| incoming-O3 | incoming-first-root | 246 |
| incoming-O3 | late-invalid-index | 460 |
| computed-O0 | computed-first-root | 492 |
| computed-O0 | late-invalid-index | 967 |
| computed-O3 | computed-first-root | 240 |
| computed-O3 | late-invalid-index | 445 |
| latched-O0 | latched-previous-ack | 992 |
| latched-O0 | late-invalid-index | 987 |
| latched-O3 | latched-previous-ack | 459 |
| latched-O3 | late-invalid-index | 456 |

All twelve changed objects are physically exactly the declared same-extent patch of their own original, with no other byte changed. Their synthetic listing bytes match the changed COFF text, and each separately retained structural report binds that object/listing and passes the exact ten-function structural prerequisite before the semantic probe.

Every refusal is the intended witness-owned semantic case/reason/discriminator, with one actual call, positive instruction delta and consistent prior/aggregate counters. Incoming probes observe first flags3 instead of1; Computed probes observe1 instead of3. Both Latched probes observe first on-token `7f812345`, the distinct current parameter, instead of previous acknowledgement0. The six late-index probes return0 instead of transactional4, have actual external stores and independently verified unequal full before/after byte hashes. Their first external store is retained. No decoder, dependency, interpreter, budget, mode or unrelated assertion failure receives credit.

## Actual invocation, cleanup and gates

Command invocation SHA256 `f8bd83d9479085d530bc0ece7d2e0bfd547f0fb84d24584f6a35eb642f4590ef` identifies the pinned Python, -I/-E/-B, exact engine/input/output arguments, explicit environment and admitted source check. Result SHA256 `3fd128f617e0a084c1bcc4d2e16c3deb1583ed4213bd52b11fcf30e040d5d7a1` records PID9860, assigned-before-resume=true, created/resumed=true, primary exit0, observed/captured stdout0 and stderr0, no timeout/overflow/capture error, cleanup_verified=true, cleanup errors[] and handle-close errors[]. Job active processes are0 at primary exit, total processes2 and peak committed memory25,440,256 bytes. One contained engine invocation is not mislabeled as a one-OS-process observation.

Elapsed2.3291901seconds is retained command accounting only; it establishes no compiler/DSP/host performance or callback deadline result. The frozen180-second/5-second process/cleanup and finite VM bounds remain unchanged.

Usage context SHA256 `3dc05824f0f803f45e2815ede6855d231a9e2fd10482819d6294d79b091fd68c` binds the actual clock/tool observation and ordinary permission. Invocation and immediate launch ages are52seconds; final age62seconds, all within300 and before reset1793293898. Ordinary permission is true and the percentage floor is null. No new account poll or current-capacity query was made by this reviewer.

The actual final source check records all428 pins, the complete inherited proof chain and the closed C0894roots/77files/894,417bytes. I freshly rechecked that C089 membership/size/SHA seal; earlier adverse histories and C088 partial-failure attribution remain intact. No old source/freeze/closed record was rewritten.

Every retained resource level reports errors[]. Preflight/before-child/postflight include the actual Git sample; the fast child poll honestly omits Git rather than fabricating zero growth. Final observed new output is3,491,402bytes under64MiB, temporary0 under64MiB and no new build pool. Final free C116,496,089,088 exceeds97,294,849,981; D994,959,319,040 exceeds4GiB; available physical RAM46,701,096,960 exceeds8GiB. Git growth30,588,588 remains below33,554,432. All historical holds/caps, the4GiB/16-process Job and observational disk/stream limits remain active. Later result/review/checkpoint metadata must receive its own fresh closure checks; this review does not preaccept future growth.

## Scope and independence

Reviewer /root/c054_native_workload authored the physical facts and witness source review, not the witness oracle, engine or runner. I used only retained file/JSON/raw bytes, hashes, literal arithmetic and independent observation analysis. No project module/function, decoder/auditor, interpreter, compiler, disassembler, Git, test or generated native code was executed or replayed.

Accepted evidence is finite selected-function interpretation on six immutable LLVM COFFs, including twelve discriminating controls and the stated bounded cases. All-export semantic admission, full Legacy18 cell authority, linked-image admission, generated DSP execution and native/runtime DSP evidence remain false/zero. Broad arithmetic-NaN behavior, event races, lifecycle/all-ten-API coverage, linked execution, DAW/listening and timing remain unverified.

