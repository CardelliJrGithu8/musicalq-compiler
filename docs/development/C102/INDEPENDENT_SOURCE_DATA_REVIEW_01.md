# C102 independent source, data and protocol review

Status: C102_SOURCE_DATA_PACKAGE_ACCEPTED

Findings: no unresolved findings. Acceptance covers the declared metadata package and future protocol, not a compiled Program/Plan, waveform, artifact, runtime or benchmark admission.

## Reviewed identities

All paths below are relative to `docs/development/C102/`. Each file was read and physically hashed; every source/interface/document binding in the manifest matched its actual bytes.

| File | Bytes | SHA256 |
| --- | ---: | --- |
| PROPOSAL_01.md | 6,065 | 364aaefaa7f9b4c9164d3887c7ba1b63ea7a66b3f05612a28cd1e9f1a9572144 |
| WORKLOAD_01.json | 15,217 | d769e7adfefa9591527a1efb9af4b0e4242a01d75c8ef138177bc1d5d2c3fd05 |
| AUTOMATION_DEV_01.json | 7,954 | 9ba64fb3d46f620468bda3646c3a26a660d139115b96cde133c196797d6915f6 |
| AUTOMATION_HOLDOUT_01.json | 7,938 | d3efc2a0009e29a853a87e8f63ff541a68f3cf198a58f3e6dbacb278f1852641 |
| MATCHED_PROTOCOL_01.md | 9,570 | fca39e6291dfdd44d7f6292c6a7e168cd7350e794f5b8437a35beefad4ce031f |

The source is unchanged `examples/math_voice.aud`, 692 bytes, SHA256 `a1a77b9665672885d09b80c7988eeab53909bb58e4e8845809c7443b9d74d448`.

## Source and interface findings

Source lines 1-29 define four `MusicalVoice` members under entry `MathVoice`, with no input, tables, delay or completion. The manifest correctly declares 17 F32 parameters and 16 state words in repeated `[F32,I32,F32,Bool]` order. Default parameter words are `[3f800000,00000000,463b8000,3e000000]` four times, followed by shared gain `3f800000`. Source persistent defaults are `[00000000,00000000,00000000,00000001]` four times. Boolean true is raw integer 1; it is not the F32 word for 1.0. Initially resting voices still retain the source gate word 1 until source-defined active updates occur.

Resolved slot names were checked from the held frontend revision `55551872c837bba9b8aef4390ea86ed459f607aa`: `frontend.rs:2245` seeds the root owner, `1000-1003` qualifies the group, `1768-1785` allocates voice-major note slots, `1535-1548` allocates states and `1500-1517` qualifies shared parameters. Names are `MathVoice.v[k].on/off/pitch/velocity`, shared `MathVoice.v.gain`, and `MathVoice.v[k].phase/count/seen/gate`. The inspected frontend source is 89,133 bytes, SHA256 `daec79ff37f01c7314c8f49170157fba366ab92a0bbf9c1a5c9f165fa3bdecb3`. This is source inspection, not a fresh frontend or Plan execution.

`src/host.rs:112-158,183-186` supports the proposed empty input, ordered step events, duplicate offsets, parameter mutation and state-only reset. It exposes no mutable state API. `src/module.rs:3-4` supplies the internal 4096-frame/1024-event limits. The protocol correctly requires preparation/default state plus complete parameter installation between alternative runs, and carry within each run. The existing `music_trace` in `tests/frontend_compatibility.rs:300-315` is a source transcription, but test-private; the protocol truthfully defers any shared-fixture refactor. It does not substitute a new interpreter or an optimized implementation for an independent oracle.

## Independent data checks

Plain JSON parsing and integer/raw-word checks established:

- Both schedules contain exactly 21 events with exact integer sequence/frame/index fields, excluding JSON booleans. Sequence is strictly increasing, frames are nondecreasing and below 16,384, and indices/names/types agree with the declared slots. Every decimal value equals its binary32 word exactly. Pitches are finite, positive and below 24,000 Hz; velocity/gain values are finite nonnegative dyadic values. Initial state vectors equal source defaults and only parameter vectors differ by role.
- Development initial pitches are 220/275/330/440 Hz; evaluation pitches are 165/247.5/370/495 Hz. Development resting intervals are voice2 `[2049,5123)`, voice3 `[7169,10239)` and voice1 `[12287,14335)`. Evaluation resting intervals are voice1 `[0,63)`, voice3 `[0,513)` and `[11263,14337)`, voice2 `[3073,7167)`, and voice0 `[6145,10241)` and `[16319,16384)`. These are parameter-comparison timeline facts, not DSP simulation or skipped-instruction observations.
- Development has differing ordered duplicate pitch writes 330 then 440 at frame4095/index2. Evaluation has 330 then 220 at frame9215/index6. The latter write is the observable final parameter value for that frame; equal-frame sequence must remain intact.
- Independent half-open assignment for blocks64/256/4096 retains all 21 events exactly once, in order, with per-call maxima2/2/6 for each role. Calls per scenario are256/64/4. Thus six alternative full-fragment scenarios plan648 calls and98,304 source frames per future admitted artifact. These are planned counts, not completed processing.

## Resolved review finding

The original proposal and both automation `rest_semantics` fields incorrectly described body/processing skipping. `src/voice.rs:1-2,76-102` grants excluded contribution and held state, without scheduling or lazy-execution authority. The repaired wording explicitly rejects physical instruction-skipping, lazy-execution and cost guarantees. No event, raw word, initialization, selector or other JSON field changed; the manifest changed only corresponding document hashes/lengths. The matched protocol is unchanged.

All five exact predecessor files remain under `artifacts/development-C102/source-review-before/intake-01/`. Their hashes were verified against the declared original five: proposal `3bf911513e8203cfb44c2620659bacd0b69af77aeb31f23d40ce13fa571050e4`, workload `b2dfa1e4d09ed9f68a76933e1054a578a430d8f65853776618009dd273839256`, development `33756024674199c7d7165984775ff5aba1f89804d62bd1ff03a200d0d55677ea`, evaluation `1fb1bb83fa1c071557347ed63e86232d4b1d2871995156b291679844cea1c7c2`, and unchanged protocol as above. The current source of the voice gate is 6,689 bytes, SHA256 `3b7314cacc7c77a7a3add6bc6870394438be56ca51d5e6c36da83837a19e801f`.

## Protocol limits and independence

The held-out role is predeclared, not blind or secret. Candidate selection must finish before its performance evaluation. The protocol separates correctness/setup from measured processing, controls initialization and partitions, requires actual artifact/policy/tool identities, matched numerical/quality/latency conditions, pilot-frozen measurement bounds and same-code/order controls. The old interval benchmark cannot run this corpus unchanged; external C/C++/Faust/Cmajor baselines are absent rather than fabricated. Batch throughput does not establish callback tails, musical quality, or corpus representativeness. Completion-only processing-effect admission does not silently extend to this completion-None source.

All five package files were authored by the Link agent; this review did not author their data or protocol. Earlier compiler/VM and numerical-harness authorship grants no independent certification of those implementations here. Only source reads, JSON/byte/hash checks, raw binary32 decoding and parameter/event metadata arithmetic were used. No project function, producer, compiler, Plan/reference evaluator, emitter, model, native host/DSP, benchmark, test or old campaign was executed. C101 and earlier closed roots were not modified. Existing false qualification flags remain original declarations; later intake must record its own outcome separately.
