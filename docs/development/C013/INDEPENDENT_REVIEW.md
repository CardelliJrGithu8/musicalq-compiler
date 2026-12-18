# C013 independent review

Reviewer: `/root/c013_independent_review`. Date: 2026-10-05. Initial scope is source, independently derived oracle and retained-data inspection only. This reviewer runs no compiler, assembler, test, generated module or timing campaign.

## Baseline source acceptance

`BASELINE_SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION`

[BASELINE_PROTOCOL.md](BASELINE_PROTOCOL.md), SHA-256 `35a61d6bdb151abba829a36b00be8cdf995ada14a06cccea521000111c0715a7`, is accepted for exactly three root-run archived C012 CLI observations: inspect the pinned eight-voice Poly source, then attempt ordinary public native and LLVM builds into fresh requested output directories. The inspect must succeed; both builds must reject their original fixed-context frame before directory creation. Complete commands, outputs, statuses, source/CLI hashes and directory checks must be retained. Unexpected predictions or side effects invalidate this baseline acceptance and require investigation before production edits.

The pinned [poly.aud](poly.aud) matches the declared source hash `422726ca09af2640ca4f1cecfb6930ceacf1d75d654ea90ea3708555fc2c6796`. Its eight voices each own eight persistent state slots and four notes; the five shared voice parameters give 64 states and 37 parameters. The source has a BLEP saw, ADSR envelope and a scalar smoothing filter, so it is a concrete audio admission case. The reported value/context/frame counts are pre-execution predictions, not compiled evidence.

The copied archived CLI and current release CLI both match `f79757be360eccbcc66cc0f98527a583899869448ed603b0bd2a4377b7f321e4`, already bound by the accepted C012 execution/delivery. Baseline observation authorizes no new Rust build, assembler, generated-code execution, timing or implementation acceptance.

## Useful bounded mechanism

The source shows that the present public native frame allocates every Plan value permanently, even when a value's last use is already past. A private closed-interval scratch mapping can reuse storage without changing the Plan's operations or public layout. Every interval is [definition,last use], and a slot becomes reusable only when last use is strictly before a later definition. All deferred state commit operands and the output are pinned through one common terminal position. Persistent state and both MXCSR words remain outside the scratch pool.

All original definitions must execute in the same source order, including unused values. No arithmetic, read rematerialization, reassociation, contraction, scheduling, rest skipping, DCE or hoisting belongs to this mechanism. Typed raw-word transport remains exact. A mapping must be checked independently for its complete extent, range, reserved-state/FP separation and live overlap. Actual native stack/displacements/unwind and helper absence remain required; a smaller declared frame alone proves no admission or correctness.

The selected API/CLI is explicit public-only compact storage through the native backend. Original public six/eight-export defaults, internal binaries, LLVM emission, frontend revision, canonical full Plan descriptor, state names/types/layout/fingerprint, event ordering/preflight, complete buffer admission and FP restoration remain unchanged. LLVM compact must reject before emission. Literal deduplication, lanes, AVX2 feature negotiation, inline probes and new language control blocks are separate questions and are excluded from C013.

## Fresh oracle frozen independently

[held-out.aud](held-out.aud), SHA-256 `cd5c23f336d96ed1757474c00fbea23dffc7ea443ac803f342e6328d69ab8dd1`, and [held-out.json](held-out.json), SHA-256 `4d44ba4a1ac5adb11c1aba3c1ccf067d26e2f96902935f7be904084495bd5ac0`, are frozen before any C013 compiler or generated execution and before their transcription by the test author.

The source declares five persistent states (F32/F32/F32/I32/Bool), two parameters and one input. Four next-state expressions and the output are defined before 300 ordered half/double pairs; they remain live until the final deferred commit/output read. The cascade produces the prescribed input exactly and becomes the fifth next-state word. This deliberately stresses more than 1,010 Plan values with a small live set. It is a storage/lifetime witness, not a realistic performance workload. Poly supplies the separate practical admission question.

For each of the eight manually selected finite inputs, multiplication by 1/2 and then 2 is exact: nonzero magnitudes lie between 1/4 and 3/2 and remain normal; negative zero stays negative zero through every pair. Remaining operations are small dyadics with exact binary32 results. Output grouping is `(select(flip,left,right)+held) + ((x*gain)+(to_f32(count)*0.125))`. The count begins at -1 and increments; flip toggles; left/right update simultaneously from their old values and bias. The manifest records every primitive/output/state/parameter word, sign-zero cases, nine ordered events with coincidences, four partitions including zero calls and three sample rates. No compiler, evaluator or reference backend supplied expected words.

| Frame | Post left | Post right | Post held | Post count | Post flip | Output |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | -1/4 | 1/2 | 1 | 0 | false | +0 |
| 1 | 1/2 | -1/4 | -1/2 | 1 | true | 7/4 |
| 2 | +0 | 1/4 | 1/4 | 2 | false | +0 |
| 3 | 1/2 | -1/4 | -1 | 3 | true | 1/4 |
| 4 | -1/2 | 3/4 | 1/2 | 4 | false | 1/8 |
| 5 | 1/2 | -1/4 | -0 | 5 | true | 7/4 |
| 6 | -1/2 | 3/4 | -1/4 | 6 | false | 9/8 |
| 7 | 3/4 | -1/2 | 3/2 | 7 | true | 13/8 |

The fresh manifest, source and expected words are immutable once handed to the test author. A malformed fixture or failed campaign must be retained and repaired under a fresh review without retroactively changing this oracle.

## Full implementation acceptance pending

No final production, tests, protocol/declaration, recorder/validator or actual compact artifact has yet been accepted. Baseline source acceptance permits only the three old-compiler observations above. No timing, numerical/language breadth, concurrent event mutation, DAW/KEEL, listening, realtime or cross-platform conclusion follows.

## Retained baseline inspection

The three archived C012 CLI observations agree with the predeclared predictions. The immutable baseline validation record is SHA-256 `0bacc663156939223c1da1ac66acfb6d837445c2d6cd202e97f253bfa46f669e`. I independently checked its source/executable/protocol/review bindings and all six raw stdout/stderr hashes. The accepted initial review is preserved as `evidence/baseline/pre-execution-review.md`, SHA-256 `209d43745a497db32c692789bde88c8c84897a3dadf4ee2a245933cfccf5c96f`; the original validation record remains unchanged.

The inspect has 2,049 ordered value definitions, 64 typed state words, 37 parameters and 2,115 original context words. Both build stderr streams contain the exact 8,536-byte public-frame rejection, both exit 1, and both fresh requested output directories are absent. The successful inspect exits 0 and has empty stderr. My separate ordinary-data reader reconstructs dependency last uses and all 65 terminal output/commit uses from the retained Plan text. Conservative closed intervals require 84 scratch words: 150 context words and a predicted 680-byte ordinary / 712-byte event allocation. This independent reconstruction executes no compiler or generated code and supplies no actual compact artifact or timing result.

## Initial compact source inspection

The saved `compact::Context` implementation covers every current Instruction dependency form, initializes unused values to definition-only closed intervals, pins all deferred commits/output at END=N, expires slots only at last<definition and chooses the lowest free slot deterministically. Persistent words and two MXCSR words are excluded. The complete original descriptor is retained and a certificate is compared with a newly computed canonical certificate before encoding. This canonical recomputation is not presented as an independent allocator proof; separate integration tests must inspect interval overlap and reserved ranges independently.

The native body now takes a scratch offset accessor; its definitions, operations and terminal commits/output stay unchanged. The original accessor retains every old Plan offset. Both public processing wrappers use the selected physical context and FP offsets, with unchanged header/buffer/event guards and calling convention. The compact context still fits wholly within the fixed frame after bookkeeping. LLVM emission and compact requests through other backends are rejected explicitly; no LLVM production source is modified. The complete inherited regression population independently counted from accepted C012 is 782 files: 480 `.bin` and 302 `.dll` files. Its reproduction is mandatory in the full gate.

One initial source compile blocker was reported before execution: writing the Result returned by `context.report` directly to `fs::write` needs error propagation first. Root owns this repair. Final source/protocol acceptance still awaits final integration tests, scripts, declaration and the repaired source.

## Final pre-execution acceptance

`C013_SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION`

Final production, five integration tests, one four-case trusted encoder test, protocol/declaration, recorder/validator and frozen raw audit source are accepted for one fresh numbered root-run campaign. No material source/protocol blocker remains. This accepts the bounded experiment for execution; it establishes no passing compiler, generated image or audio result yet.

All three source/test findings were repaired before any C013 build or generated execution. The report write now propagates its Result before writing. A stale-certificate test mutates a semantic parameter initial word rather than the intentionally descriptor-excluded Plan name. The hand-built over-bound Program gives added slots their required owner-prefixed identities and verifies the Program before expecting stack rejection. No frozen oracle, count, bound, byte gate, scope or tool flag was changed.

The structural test independently reconstructs dependency last uses, reserved extents and closed interval overlaps. Its planted malformed certificates cover shortened offsets, wrong scratch capacity, persistent/FP aliases, terminal unpinning, output/commit and definition/operand collisions, descriptor changes, stale semantics and malformed Layout policy/frame/map. A small structural-only source covers remaining unary/integer/Boolean operand forms without creating additional images or tests. The fresh source explicitly exceeds 1,010 values. Its exact finite typed output/state/parameter words, negative-zero held word, event order, partitions including zero calls, three rates and six complete MXCSR words bind to actual direct/in-place/splitter routes. The effect pair also executes a separately inspected four-frame exact dyadic timeline. Poly executes a finite, nonzero three-rate Plan-reference differential with per-partition state/parameter checks and an allocated misaligned ignored-input probe; it is explicitly a comparator rather than an independent oracle.

The four encoding cases retain compact ordinary/event pairs, exact ordinary prefix preservation in the event image, unchanged default lifecycle leaf bytes where legacy admission succeeds, complete original/trusted text/xdata and six resolved pdata relocations, short/long actual stack forms, descriptors/maps and disassembly/unwind logs. The record's independent descriptor-tag reader reconstructs every lifetime and checks closed-slot exclusivity, reserved cells and peak storage. It requires the actual Poly context/frame counts 84/150/680/712 and the exact original 2,049-value descriptor rather than treating the shorter context as a new semantic Plan.

The recorder requires this exact C013 marker, freezes and copies exact source/review bytes before the first new compiler command, retains the producing CLI and preserves every failed numbered attempt. It requires all 90 positive release tests in groups `[10,8,1,13,8,8,4,1,5,1,6,8,9,8]`, all 782 complete inherited binaries, seven compact images and four new encoder cases. The inherited ten ordinary/thirteen event public images, four ordinary/four event encodings and external twelve-build/eighteen-PE/three-derivation comparison remain mandatory. C003-C012 records and executable archives are checked without changing them. Baseline review bindings resolve the retained original review snapshot; full historical source drift requires the delivered exact Git checkpoint. Current Git delivery additionally requires the later retained raw PE report.

Root's frozen raw reader will separately inspect all eleven processing functions in the seven actual compact images. After the campaign this reviewer will independently parse retained PE/COFF bytes and inspect the complete result/hash chain, without executing compiler, assembler, tests or generated code. Full source/FP/event/state guarantees remain the selected finite contracts; no performance, realtime, broad parity, concurrency, DAW/KEEL, listening, delay, LLVM compact or cross-platform claim is admitted.

I checked Python ASTs, the source-only frozen transcription binder, retained baseline binding and all unchanged-production SHA declarations. The inspected source-path population has 124 files before adding the immutable full-review snapshot. Aggregate SHA-256 over sorted `relative_path:sha256\n` entries is `ca29aa039954a4897eb3594e9da12f83bab53ea656163a9ad14af9fa85c5cfdd`. No C013 attempt directory existed during this final source inspection. The frozen fresh source/manifest retain their original SHA values above. Individually inspected acceptance boundaries are:

| File | SHA-256 |
| --- | --- |
| `src/compact.rs` | `1eadb35941eca8cdb20e063e51fd0d45d70979de76033b92f6500ad334f17c8d` |
| `src/native.rs` | `417f8a95d0f9b03979d601f214b48cfcb0f3558f4b3f69b055d969f4cff68dfd` |
| `src/native_public.rs` | `025f36549af54424f3111a52e3caa8693249b00a7d3d4ec0a84831a208b6665d` |
| `src/public.rs` | `06f610fe5f55785904c2b16147e43c0d7c9e7d850e82216a6682070e9bb6dacc` |
| `src/main.rs` | `d60fc1f037e99bad7b78317b24bb457ec6bcb0ce207ea141da42c26b421031ed` |
| `tests/public_compact.rs` | `7cd67f3d69e8859c00dfc66920b59caba546fbb3928cb20ee495909e1131fe28` |
| `tests/compact_encoding.rs` | `b725dd1130a1d60aea6cab70111f8abf49974877d84689f68f02d5d987e35a75` |
| `tests/fixtures/public_compact_held_out_data.rs` | `627c0df5eee80dfdfd33d54516b49f48913787c745fe42b0856fdf13cd4eab6c` |
| `scripts/record_c013.py` | `7c715677de8f3ed9a7f127aadb8ddbf8bd9281d47da1c128ce61f0e9369ce68b` |
| `scripts/validate_c013.py` | `89fb1a2014835cd59825c06757bf0bafa054b41071900d6740e25d3705fd2130` |
| `scripts/evidence_integrity.py` | `c4a1857c1074ec2cefd3528bd2d2b241f90d44475a66b5c4b2187a73f616b269` |
| `docs/development/C013/EXPERIMENT.md` | `b6e1f88cd64fa2f6a35369bdf2641ca34e3c1c56e4b27e4cc694ae87d2aac685` |
| `docs/development/C013/declaration.json` | `3ba0d656beb3f375cba331f67e3d6826acacc0e556c1e420e6368158c8f66665` |
| `docs/development/C013/evidence/root_pe_audit.py` | `77e468744bc9ef247d84dbee761e74eac5654f230e46f9d1b1c5267fca6b497d` |

Any required failure or producing-source/protocol mutation rejects the affected attempt. Preserve its exact sources, CLI, outputs, logs and artifacts, repair the falsified issue, and obtain renewed acceptance before a fresh numbered campaign. The immutable oracle and original 90/782/4096-exclusive/no-fallback requirements remain unchanged.

## Attempt 01 retained rejection and renewed source acceptance

`C013_SOURCE_PROTOCOL_REACCEPTED_AFTER_ATTEMPT_01`

Attempt 01 built the release CLI successfully, then Rust rejected test compilation with E0308: the query canary's `*mut u32` argument does not match the pinned host export's `*mut Requirements` type. No test body or generated module ran. This reviewer missed that typed-signature mismatch in the initial source review. The original rejection, logs, all 125 pre-execution source/review bindings, source copies and producing CLI remain retained; they establish no numerical acceptance.

I independently checked both command-log hashes, all retained source/artifact hashes and every archived pre-execution source binding. The retained attempt compiler SHA-256 is `1f1a97d1e7ef36c85b85f0120e1d0bac12a3d1f48b00880925d56b0dd9cd17d2`. Comparing the repaired test directly with its immutable attempt-01 source proves exactly one change: `query.as_mut_ptr()` becomes `query.as_mut_ptr().cast()` in the query call. The fourteen-word aligned backing, requested 48 bytes, twelve requirements words and two untouched trailing canaries remain unchanged. All other original frozen files retain their exact hashes.

The repaired `tests/public_compact.rs` SHA-256 is `6dc95219eca2d642d01ebcb4f37d45ad0244438babec0bfb2d3b46831651141a`; the new retained root-cause note SHA-256 is `19cdec4140ff6506b54c9c64e63f756efc3eb5fe9ec515b344cae191c1b3c93c`. Before the fresh attempt-02 review snapshot, the 125 source-path entries have aggregate SHA-256 `dbeddfd56e99bfb6972c72d6dcb47dee33463a8997a9192d1ec3fb3f4abd9587`. The source-only frozen-data and original baseline bindings pass again. Production, protocols, oracle words, frontend pin, all 90 tests, 782 inherited binaries, seven compact images, four encoder cases and strict stack/no-fallback requirements remain unchanged.

The focused repair and unchanged full protocol are accepted for one fresh numbered attempt 02. Preserve attempt 01 without overwriting it. This renewed source acceptance authorizes execution of the same gate; it supplies no successful retry or runtime result.

## Retained-data path adapter accepted before use

`C013_READ_ONLY_PATH_ADAPTER_ACCEPTED_BEFORE_USE`

The frozen attempt-02 execution record remains SHA-256 `c1f2ff5b4870cae4ba0593da07eabf2e3a9e47b2b4c63d0e9080e41b40796176`. The later root raw report is `a82eabf765b708f5af0bfe6849018822df72d69bcd73681e69fdb8f512ab7b5c`. The original postcheck rejected at its expected-key membership assertion because the immutable PE bindings spell DLL paths absolutely while the raw report spells the same files relative to the repository. I independently resolved all seven pairs to the exact same retained files and checked their recorded and actual hashes and all eleven expected frame keys. The retained rejection and complete original reader logs establish this path mismatch; no compiler, test or generated module ran in that reader.

I source-reviewed `scripts/validate_c013_delivery.py`, SHA-256 `107b7787dc05d112057be318228ab5375f2fb8650a5bf38a5f7df75c369fc754`, and its declared protocol before first use. It deep-copies the record only inside the root-PE helper, resolves each expected DLL path under ROOT, rejects a path outside ROOT, requires its relative artifact key and SHA to match, and calls the unchanged helper. Every other original main check sees the original record. The unchanged frozen validator is `89fb1a2014835cd59825c06757bf0bafa054b41071900d6740e25d3705fd2130`; the adapter also checks its declared bindings, this acceptance marker, and its own Git bytes when Git-head validation is requested. I checked the adapter AST and every repair binding using ordinary source/data readers, without invoking the adapter.

The protocol SHA-256 is `3ed7416de6629e4175bc3a2accb391c34c045ec60118c0a7d1b8f9e369a496b0`, retained rejection manifest `c74897b394d509d5944b8750cc573926f78397f9c01d6d12b13d04b5a573e0fe`, and repair manifest `c257ac7d453bbdd504e54a2a8d1a92b243450bc006c9c3cb292343d988cf0e90`. This separately bound reader-only repair is accepted for retained-data validation. It changes no producing source, oracle, binary, frame, count, comparison or admission criterion and requires no repeat compiler campaign. Any further failed data check must be retained and investigated. Full independent post-execution hash-chain acceptance remains pending below.

## Independent retained-data review passed

`C013_INDEPENDENT_RETAINED_DATA_REVIEW_PASS`

Attempt 02 passes the declared bounded C013 gate. I independently checked the immutable execution record `c1f2ff5b4870cae4ba0593da07eabf2e3a9e47b2b4c63d0e9080e41b40796176`, all 126 frozen source hashes and archived source copies, 4,341 artifact hashes, 212 historical evidence hashes, six prior-attempt bindings, the retained producing CLI and all twelve command logs. The release log has exactly the fourteen declared positive groups totaling 90 tests. Each of all 782 inherited binary pairs compares byte-for-byte equal with accepted C012: 480 complete `.bin` and 302 complete `.dll` files. The inherited ten ordinary/thirteen event public images, four ordinary/four event encoder cases and external twelve builds/eighteen PE reports/three COFF derivations remain bound. Attempt 01 remains a retained compile-only rejection. The current canonical review preserves the exact attempt-02 pre-execution review as its unchanged prefix.

My separate retained-byte readers do not import the production compiler, recorder, validator or root audit reader. For each of seven DLLs they parsed the PE32+ x64 header, zero timestamp/entry point, exact six/eight export table and executable section mappings, absent import directories, sorted runtime-function records, actual processing prologue/epilogue instruction bytes and actual unwind allocation. All eleven functions allocate a positive frame congruent to eight modulo sixteen and strictly below 4,096. Short and long SUB/ADD forms match the corresponding ALLOC_SMALL/ALLOC_LARGE records; event frames add exactly 32 bytes. Complete retained object disassemblies contain no calls. These results independently agree with all eleven entries of the separately hash-bound root raw report `a82eabf765b708f5af0bfe6849018822df72d69bcd73681e69fdb8f512ab7b5c`, whose frozen reader source remains `77e468744bc9ef247d84dbee761e74eac5654f230e46f9d1b1c5267fca6b497d`.

| Case | Original values | Persistent words | Compact scratch words | Physical context words | Actual ordinary frame | Actual event frame |
| --- | --- | --- | --- | --- | --- | --- |
| Effect | 8 | 1 | 5 | 8 | 104 | 136 |
| Fresh witness | 1,221 | 5 | 12 | 19 | 152 | 184 |
| Pinned eight-voice Poly | 2,049 | 64 | 84 | 150 | 680 | 712 |

The original descriptors retain respectively 11, 1,228 and 2,115 context words. My own descriptor-tag reader reconstructs each definition's operands, complete last-use table and common END=N output/commit pinning, checks every shared slot's closed intervals for overlap, checks reserved state/FP ranges and pool extent, and independently sweeps live intervals to recover the exact scratch peaks above. The context report, full descriptor bytes, metadata and actual frame agree for all seven API/CLI images. CLI fresh event bytes exactly equal API fresh event bytes. Poly's actual 680-byte ordinary and 712-byte event allocation replaces the retained old compiler's 8,536-byte admission rejection; no semantic descriptor is shortened to obtain admission.

My independent COFF readers compare the four tiny/effect/fresh/poly original/trusted fixtures' complete `.text` and `.xdata` bytes and all six resolved ADDR32NB relocation meanings. They also check exact ordinary text prefix preservation, matching ordinary/event first unwind record and first three relocations, and the retained disassembly's absence of helper calls. Event text extents are 2,533 / 3,275 / 49,811 / 96,358 bytes. These fixture checks complement the complete 782-file default byte gate.

The fresh source/manifest keep their original independently frozen hashes. I separately parsed every Rust input/output/initial-state/initial-parameter/post-state/post-parameter word, event tuple, rate and partition and compared it with that immutable manifest. No expected value was obtained from generated or reference execution. The six/eight-export fresh tests bind those exact finite words, including held negative zero, early values live across late churn, simultaneous typed state commits and coincident events. Poly remains a useful finite Plan-reference differential, not an independent oracle. I also read the pinned frontend's exact Git object bytes and tree and checked every declared hash at revision `63963bbcaf10b6cf01e1df1909239981d4a192a1`; the pin is unchanged.

The separately accepted read-only path adapter subsequently passed the unchanged original validator. Its retained accepted status is `3ff49726ab4e5bb0abfedbe3d47f8fc0c1a734122fb81ffc95be45ff181c5ae2`, with complete accepted reader log `74d16044a79039510d25394250b0a6e9b87e415c0553ed1075fffda13319d179`. The adapter and original rejected reader remain separately bound as documented above. This is an evidence-reader path spelling repair; it relaxes no compiler, byte, oracle, stack, unwind or count criterion.

I executed no compiler, assembler, test, DLL, generated audio or timing campaign in this review. Acceptance supports explicit Native public compact admission and the selected finite state/event/FP and default-byte contracts. It supplies no speedup, realtime, subjective audio quality, broader numerical parity, concurrent mutation, DAW/KEEL, LLVM compact, delay or cross-platform conclusion. Final delivery still requires the root-owned exact source Git checkpoint and retained delivery bindings.
