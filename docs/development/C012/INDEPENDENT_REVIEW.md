# C012 independent review

Reviewer: `/root/c012_contract`, independent of production and test authors. Date: 2026-10-03. Initial status: `AWAITING_SOURCE_PROTOCOL_REVIEW`. The reviewer performs source, oracle and retained-byte inspection only; no compiler, test, assembler or generated module execution. This initial entry authorizes no execution.

## Useful scope and exact source authority

The actual pinned `63963bbcaf10b6cf01e1df1909239981d4a192a1:src/host.rs` exposes `Instance::process_events` and `process_events_in_place`, both of which return status 1 immediately when the optional pair is absent. Its explicit splitter accepts separate input/output slices and has no corresponding in-place splitter method. C011's integration test implements a private raw in-place splitter. Consequently the opt-in pair has a concrete compatibility purpose: the actual public host can use its safe single-slice timed-processing API. Export count or fewer host calls alone supplies no performance evidence.

The optional source API is `public::build_with_events`; the explicit CLI switch is `build SOURCE --abi public --public-events`. Existing `public::build` and CLI builds without that switch must preserve all complete C011 `.bin`/`.dll` bytes. No internal ABI, default backend, optimization, frontend pin, public state layout/fingerprint or numerical policy changes are admitted. Both exports must be present together; the pinned loader rejects a half pair.

The reviewer read the exact Git objects for `src/host.rs`, `src/backend.rs` and `tests/events_contract.rs` from that revision, without using or altering the upstream working tree. They establish the following extension:

| Export | Exact C-compatible signature |
| --- | --- |
| `aud_query_events` | `i32 (*)(EventRequirements*, u32 bytes)` |
| `aud_process_events` | `i32 (*)(u32* state, const f32* input, f32* output, u32 frames, const Event* events, u32 count)` |

`Event` has alignment 4 and size 12: offset/index/value are at byte offsets 0/4/8. `EventRequirements` has five ordered `u32` fields, alignment 4 and size 20. Query success writes exactly `[1,20,12,4,4096]`; invalid placement or a supplied size below 20 returns 1 before any write. Larger supplied size does not authorize additional writes.

Raw processing status precedence is prepared-state/header 1, requested-frame bounds 2, complete event admission 4, sample-buffer admission 3, then success 0. Count is capped at 4096. A count of zero ignores the event pointer. Nonempty lists require aligned placement, a complete overflow-free range, nondecreasing offsets strictly below `frames`, and parameter indexes below the module's parameter count. Events at the same offset apply in array order before that frame. All value bits are transported exactly without smoothing, clamping or floating-point arithmetic.

Nonempty event ranges must be disjoint from public state and output; their overlap with read-only input is allowed. Exact input/output aliasing therefore excludes event overlap with that shared buffer. The event pair retains C011's stronger complete-user-range checks rather than weakening them to the pinned backend's start-address-only checks. These address checks do not prove mapped/readable/writable memory: valid accessible allocations and exclusive instance mutation remain raw caller obligations. Positive processing retains C011's exact-alias-or-disjoint input/output policy and state/sample disjointness. Generator input is ignored. Zero frames accept only zero events and skip sample-buffer admission.

The complete list is validated before parameter/state/output writes or MXCSR mutation. Late invalid records therefore reject the entire call. The deterministic audio contract assumes an immutable borrowed event list during a call. Post-preflight event rereads still require bounded index checks and bounded monotone progress, so a reread cannot select unchecked state storage or create an unbounded buffer interval. The pinned backend uses volatile reads, repeats parameter-index checks and clamps segment ends; its own tests include a racing writer and deterministic changing-read adversary. C012 retains defensive source guards but does not claim that these tests have been reproduced or that concurrent mutation has defined audio semantics. LLVM's [volatile-access contract](https://releases.llvm.org/22.1.0/docs/LangRef.html#volatile-memory-accesses) preserves volatile accesses, but supplies no cross-thread synchronization.

## Calling convention and fixed-stack obligation

[Microsoft's x64 calling convention](https://learn.microsoft.com/en-us/cpp/build/x64-calling-convention?view=msvc-170) assigns the four pointer/integer arguments to RCX/RDX/R8/R9 and later arguments to stack slots after the 32-byte shadow store. Thus events/count are read from entry RSP+40/RSP+48, adjusted by the actual fixed allocation. Only the low 32 count bits are meaningful. Used nonvolatile GP/XMM registers need preservation; full caller MXCSR restoration remains the compiler's stronger normal-return promise.

[The prolog/epilog rules](https://learn.microsoft.com/en-us/cpp/build/prolog-and-epilog?view=msvc-170) require matching static unwind records for stack allocation and a restricted epilog. The helper-free allocation remains strictly below 4096 bytes. Source-level frame formulas cannot establish the emitted LLVM frame, spill savings, valid unwind or speed. Actual object/image prolog, epilog, GP/XMM saves and unwind bytes must agree for both processing exports. Any helper call, import, unsupported unwind, excessive stack or fallback rejects the build. Native exceptions, mapped-memory recovery and cross-platform behavior remain outside this gate.

## Fresh oracle frozen before transcription and execution

The reviewer froze [held-out.aud](held-out.aud), SHA-256 `506448006cc145e6fcfc88295f21e5243dc419e7833a5727456de677d3ecdea5`, and [held-out.json](held-out.json), SHA-256 `57bab054a0594891d4709261a7177e19be11e0ac5d4137d67418660166d9fe17`, before notifying the test author. The source explicitly declares each immutable local with `let`; the previous C011 fixture grammar failure is not repeated. No implementation or floating-point reference program supplied any expected word.

This distinct eight-frame input effect has two F32 parameters and ordered F32/F32/I32/Bool states. At frame n it applies every event at n, computes output from old states, then simultaneously commits `a=b+drive` and `b=a-bias`, increments count and toggles choose. The exact output grouping is `selected + ((x*drive) + count/8)`. Nine records include last-write-wins coincident drive changes at frames 0 and 3, negative-zero drive at frame 6 and negative-zero bias at frame 7. Four partitions include zero calls; rates 8000/48000/192000 have the same expected table because this source contains no `sample_rate` operation.

| Frame | Post a | Post b | Post count | Post choose | Post drive | Post bias | Output |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | -1/4 | 1/4 | -1 | true | 1/4 | -0 | -1/2 |
| 1 | 1/2 | -1/4 | 0 | false | 1/4 | -0 | -1/2 |
| 2 | +0 | 3/4 | 1 | true | 1/4 | -1/4 | -3/16 |
| 3 | 1/2 | 1/4 | 2 | false | -1/4 | -1/4 | 3/8 |
| 4 | +0 | +0 | 3 | true | -1/4 | 1/2 | 3/8 |
| 5 | -1/4 | -1/2 | 4 | false | -1/4 | 1/2 | 3/8 |
| 6 | -1/2 | -3/4 | 5 | true | -0 | 1/2 | +0 |
| 7 | -1/4 | -1/2 | 6 | false | 1/2 | -0 | 7/8 |

Each arithmetic primitive is a small exact binary32 dyadic with fewer than 24 significant bits. The manifest retains every input, primitive, output, state and parameter word. Frame 5's multiplication produces negative zero; frame 6's multiplication and cancelling output produce positive zero under the processing mode. These transport and sign witnesses complement the existing C010 effect/typed-voice and C011 generator tables. They provide finite event/state evidence, not arbitrary NaN arithmetic or broad accuracy proof.

## Source acceptance still pending

The final source, six independent event integration tests plus one separate encoder test, CLI witness, protocol/declaration and recorder/validator have not yet been accepted. The intended complete suite is 84 tests and must retain every inherited C011 generated-byte binding and historical evidence. Actual optional builds must comprise the three backend variants for all four fixture families plus the loaded CLI witness. Default six-export modules remain in the inherited gate. No timing, DAW/KEEL, listening, concurrent-mutation, exception recovery or hard-real-time acceptance follows from this initial review entry.

## Source inspection before the final protocol

The native writer appends the query/event functions after the existing six function byte ranges. Its default path and the first six ranges/metadata remain unchanged. Event processing reads the stack-passed pointer/count using `frame+40`/`frame+48`, preserves caller arguments in its own frame, validates the full event list before sample-buffer admission, then enters the full MXCSR window. Its private context starts at offset 96; its allocation is `align16(context_words*4)+104`, 32 bytes above the existing frame. A stored cursor is bounded by the original admitted count; each consumed record advances it. The frame loop progresses independently. Offset rereads can delay or skip an event but cannot enlarge the sample interval; indexes are checked again before a raw integer value store. The reviewed tick body clobbers only RAX and XMM0/XMM1 in addition to its declared inputs, leaving wrapper pointers and the sample-rate word intact.

Both native processing functions now have distinct static runtime-function records. The writer binds each range to its actual subtraction prolog and addition/return epilog, and supplies six `.pdata` ADDR32NB relocations. Fixed version-1 `.xdata` entries remain eight bytes each. Four independent assembler cases compare complete text/unwind bytes and normalized relocation meanings; the tiny and large cases exercise short and long allocation forms. Malformed event frame and epilog metadata reject. The test also compares the six-function text prefix and metadata directly with the default encoder. These are reviewed test obligations, not completed assembler results.

The LLVM event wrapper preserves the unchanged six-export IR and appends two definitions. Its fixed context/block allocations are in the entry block. It reuses the exact compiler-owned six-export buffer preflight after the new event preflight. Each preflight/apply cursor is bounded by the admitted count; reread indexes are checked before writes. A future offset is selected only when it is strictly above the current start; the resulting segment end is capped at frames, so each actual segment is positive and bounded. The existing always-inline constrained body retains persistent context across segments and restores the complete caller MXCSR after each segment. Integer event updates between segments do not modify FP state. All state copies occur after admission or normal completion.

The six integration tests were inspected source-only. They use actual pinned host direct, direct in-place and explicit-split routes under all six caller modes; check exact output/state/parameter words at every positive partition boundary; retain zero-call state; cover the independent C010 effect/typed-voice and C011 generator tables; transcribe the fresh reviewer manifest without computing its expected samples; exercise 4096 frames and 4096 coincident events at the final frame; and test full late-error rejection, header/frames/events/buffer precedence, release/reset/reprepare, required exclusion from writable state/output and permitted read-only input alias. Exceptional parameter payloads have exact transport expectations without asserting their arithmetic output payload. The final test exercises a real loaded CLI event module and logical event-frame rejection before file emission. The test author was asked to include oversized query canaries and malformed low/cross-user-limit event placement before the final freeze.

The intended full release groups are `[10,8,13,8,8,4,1,1,6,8,9,8]` (84 tests). The inherited complete-byte population is 743 files: 454 `.bin` and 289 `.dll` files from accepted C011. The old CLI archive manifest identifies SHA-256 `8afb8bd808d7a8c98c6380da03796bb3b3453821259f90f3f9b422186a0f3774`, copied before a C012 build. These bindings and the final recorder/validator still require independent inspection before an execution marker is appended.

## Final pre-execution acceptance

`SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION`

The final production, independent tests, protocol/declaration and evidence scripts are accepted for one fresh numbered campaign. No material source/protocol blocker remains. This is permission to execute the frozen bounded experiment, not a passing compiler or generated-audio result.

The explicit `--public-events on|off` switch defaults off and accepts an enabled request only with `build --abi public`. `public::build_with_events` selects the optional pair; existing `public::build`, six-export emission, internal behavior, original constrained block/tick semantics, numerical mode, source pin and full offline descriptor remain unchanged. Opt-in metadata now declares the event maximum frame rather than the smaller ordinary frame. The PE verifier accepts exactly the selected six or eight distinct executable exports, requires an actual runtime-function entry for each processing export, bounds all decoded frames and GP/XMM save extents and rejects imports. Actual helper-call absence and unwind/instruction agreement remain execution/inspection requirements.

The final six event tests include an oversized 64-byte query with a 72-byte allocated backing and thirteen trailing-word canaries. Nonempty low and cross-user-limit event pointers and a maximal u32 count reject before dereference. Full-list rejection precedes any parameter, persistent state or output mutation. Raw 1/2/4/3 precedence is explicitly distinguished from safe host-wrapper slice prechecks. The direct/in-place/splitter traces bind every finite prescribed word to independent expectations; the fresh manifest's complete transcribed arrays agree. The logical ordinary-admitted 4072/event-rejected 4104 frame establishes pre-emission refusal rather than executing a near-page fixture. The CLI witness builds and loads the fresh source and compares its whole DLL with its native API counterpart.

The separate four-case native event encoder test retains `default.obj/default.bin` as well as original/trusted objects, assembly, disassembly, source, command and unwind artifacts. It checks the complete default six-function prefix and both processing records, full text/xdata equality with the independent assembler, six resolved `.pdata` meanings, small/large frame forms, and malformed event metadata rejection. The recorder independently re-parses these artifacts; it does not substitute test metadata for their actual bytes.

The recorder freezes and archives exact source bytes before the first compiler command, including the independent review snapshot and root raw-PE audit utility. On failure it retains those pre-execution bytes, post-failure source hashes, produced artifacts, command logs and any successfully built attempt compiler executable. No failed attempt may be overwritten. The validator binds all 84 release assertions, 743 inherited complete-byte comparisons, thirteen optional event images, ten ordinary public images, four new/four existing encoder cases and the external twelve-build/eighteen-PE/three-derivation campaign. It checks all C003-C011 historical evidence/executable archives. Historical source drift requires the delivered Git checkpoint and archived oracle transcription, rather than new code being treated as old proof.

Root's post-execution utility independently decodes the actual prolog/epilog and unwind operations for both processing exports in all thirteen event images (26 function inspections), with its source and report hashes bound to the execution record. This retained-byte inspection runs only after the complete campaign; it does not load generated code. The reviewer will inspect actual results and raw byte bindings before final acceptance.

The independently inspected recorder-order population contains 104 source files before adding the immutable review snapshot. Aggregate SHA-256 over `relative_path:sha256\n` entries is `478d50a6da2789be3a14dc45cde83604ccd62d8781f71aeed8b3453315bb7548`. No C012 execution-attempt directory existed during this inspection. The currently installed old release CLI and copied archive both agree with the declared pre-C012 hash above. Individually inspected boundary hashes:

| File | SHA-256 |
| --- | --- |
| `src/public.rs` | `e2a8aa6b9ff5981f091a78d98fcecf4f7f4f4538b752bf2e1ff801554aa4389b` |
| `src/public_events.rs` | `5f6da9af44aa231b596e6102459e97aa9d89b4f2028c99c2dd7eb5429af074fc` |
| `src/native_public.rs` | `874c7bd1eeedf21478afb439bd0a6652763a6e2495aabfd20715cfc90ca69c42` |
| `src/public_image.rs` | `e7ab26687c5316824623613c8c175cca7d6b25badcad4755c4d382ab18cfc541` |
| `src/main.rs` | `da12647157bb02b9e6c6e73f27505d2b9b2e29e2e425b0aba4a48ebfc1caf3f7` |
| `tests/public_events.rs` | `5a15372703fa6fcbd47ff62b82ab2f75b5d9315a0ffca4cc0168a7567e29e5dc` |
| `tests/public_event_encoding.rs` | `df44d3f5cc1def0a6296ebf3fb99b24495bb3d5467e841b9e785c63580f87698` |
| `tests/fixtures/public_events_held_out_data.rs` | `052be167e643624c9a73a22cf7fc9f5ed3e79aab0d54d1dd7a8972c94e5159cd` |
| `scripts/record_c012.py` | `77762f03bf724f9ce796e117ed8aa7898814bd8c78c9fe6ce77d20464abc3bbc` |
| `scripts/validate_c012.py` | `d086536dcae79813d86585b429949446bb0b4e91ebba8f628e8dc889bfb2268c` |
| `scripts/evidence_integrity.py` | `c9153566ce46fe90b0c8ad40797393316afd90b28621f3fcb2ce4d13a0f629da` |
| `docs/development/C012/EXPERIMENT.md` | `8fa62e35ffccaae9b3c3a6e85845210736f3eac9c1f9e51c95cea1881bc1d23a` |
| `docs/development/C012/declaration.json` | `a46ae6ce0ed8c11fc4e6cc7ce885b17b92518cb98afdba37c2809aad361815b7` |
| `docs/development/C012/evidence/root_pe_audit.py` | `38e303d69250fc204d24304deb247ecc2357b13913afdcd321e3ec3a2b5420b0` |

Any source/protocol mutation or failed required condition rejects this acceptance for the resulting run. Preserve the failed attempt, explain the cause and obtain renewed source acceptance before executing a fresh campaign. The fixed source/oracle words, all 84 tests, every inherited byte comparison, strictly sub-page frames and no-fallback policy remain unchanged. Selected immutable-event host compatibility is the only proposed result; performance, concurrent-mutation semantics, callback deadlines, exception recovery, DAW/KEEL, listening, broad numerical/language parity and cross-platform behavior remain unverified.

## Post-execution independent review — accepted

`SELECTED_COMPILER_PUBLIC_EVENTS_INDEPENDENT_REVIEW_PASS`

Attempt 01 satisfies the frozen C012 gate. The execution record is SHA-256 `bd7ce31b5664588973834561ddcbc494cd091f8d339049ed1a60a74cc02c5ad1`; the retained root PE report is SHA-256 `19ebd52182f499e052d6b0fd67ad6f9a5874aaa430144c311034d4f320b0b177`. This reviewer performed source inspection, ordinary data hashing and independent raw PE/COFF parsing only. The reviewer ran no compiler, assembler, tests, generated code or audio measurement.

The raw release log contains the declared positive groups `[10,8,13,8,8,4,1,1,6,8,9,8]`, totaling 84 passing tests. All eleven campaign command logs have successful exits and their recorded hashes agree, including the locked offline build/test and C003-C011 historical integrity checks. I independently recomputed all 743 complete inherited comparisons against their C011 paths: 454 `.bin` and 289 `.dll` files agree exactly. All 3,904 retained artifact/source/archive bindings, 193 historical evidence bindings, 105 frozen source/review bindings and the producing release executable agree with the execution record. The live review still begins with the exact accepted pre-execution snapshot. The fresh source, manual oracle and direct Rust transcription retain their original hashes and words.

My separate raw-byte reader found the exact eight distinct executable exports in each of thirteen actual compiler-owned DLLs, with zero timestamp, no entry point and absent ordinary/bound/delay/IAT import directories. It uniquely matched both processing exports to their actual runtime-function records. LLVM O0 also legitimately retains runtime records for the other six exports; the contract requires both processing records and does not require only two total records. For all 26 processing functions, decoded machine prolog operations agree exactly with reversed unwind operations. Actual stack restoration, reversed GP pops, return instructions and matching XMM restore addresses agree with those saves. Across this set, all 95 GP pushes and 35 XMM save/restore slots were inspected. Every selected frame is 8 modulo 16 and strictly below 4,096 bytes; every save extent fits its actual allocation. The retained object disassemblies contain no call instructions. These data checks agree with the root report, without executing its audit utility.

| Fixture | Native ordinary/event | LLVM O0 ordinary/event | LLVM O3 ordinary/event |
| --- | ---: | ---: | ---: |
| C010 effect | 120 / 152 | 232 / 328 | 120 / 136 |
| C010 typed voices/rest | 488 / 520 | 1,000 / 1,112 | 664 / 728 |
| C011 no-input | 168 / 200 | 360 / 456 | 168 / 232 |
| Fresh C012 effect | 184 / 216 | 360 / 472 | 200 / 248 |

The actual CLI fresh DLL matches its API counterpart completely and repeats its 184/216-byte frames. Each actual processing maximum agrees with the image metadata. The maximum selected processing frame is 1,112 bytes, from the C010 typed fixture through LLVM O0.

I separately decoded all four new encoder cases (`tiny`, `effect`, `typed-generator`, `large`) from their retained COFF objects. Original and trusted objects agree on complete `.text` and `.xdata`, and all six `ADDR32NB` relocations agree after resolving symbol/section/addend meanings. Both processing ranges, actual fixed allocation/deallocation instructions and small/large unwind forms agree in each case. The event frame adds exactly 32 bytes to its ordinary counterpart. The original event text contains the complete retained ordinary six-function text as an exact prefix, and both `.bin` files match their respective actual object text. All forty required new encoder files are retained. The large event encoder fixture uses a 1,720-byte frame; it remains within the same strict bound and is separate from the thirteen selected runtime images.

The recorded passing tests are meaningful for the stated scope because their frozen source binds the independently derived finite audio/state/parameter words to actual direct, one-slice in-place and explicit-splitter host calls, all selected partitions and six complete MXCSR modes. The query canaries, event/count/range/alias rejection, late-error atomicity, list ordering, maximum admitted frame/event counts and unsupported pre-emission layout rejection remain the originally accepted assertions. Exceptional values are tested as exact parameter transport, without claiming arbitrary exceptional arithmetic. No declared test, oracle word, source hash, flag, frame bound or inherited comparison was weakened or changed after execution.

For precision, the pre-execution paragraph about report hash binding describes the complete evidence chain, not an embedded report hash inside the already-written execution record: the audit utility source is included in the frozen source bindings; the later PE report binds the immutable execution-record hash and utility-source hash; final delivery must bind the report hash. Appending this post-execution decision preserves the immutable pre-execution review prefix.

No material contract, source, oracle, test or retained-result blocker remains. C012 is accepted for the selected compiler-owned Windows x64 immutable-event ABI and pinned host workflows. Delivery must preserve these exact execution/report/source bindings and retain the original six-export default. Timing, hard realtime, concurrent list mutation, mapped-memory recovery, delays, broader language parity, native DAW/KEEL, listening and other platforms remain unverified.
