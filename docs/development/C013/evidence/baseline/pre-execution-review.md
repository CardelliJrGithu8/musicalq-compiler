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
