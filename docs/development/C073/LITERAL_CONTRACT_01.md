# Independent finite large-block Incoming contract

Canonical source is C035/C064 Incoming, SHA `722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980`. Expected semantics are integer words: import quiet once as full-word nonzero; each tick reads current raw on/off, evaluates `[incoming_quiet,on,off,1,0]`, captures `[1+2*incoming_quiet,on,off,0]`, commits quiet1, then writes positive-zero audio. Capture precedes commit. Later ticks see committed quiet. Parameter payloads never undergo floating conversion/arithmetic.

The new auditor supplies `audit(object_bytes, listing)` and `mutants(object_bytes, listing)`; it reuses pinned C065 structure/decoder/ISA and an unchanged instruction-loop method. A freshly constructed machine owns `STATE_BANKS=(0x200000,0x200038)`, OUTPUT 0x300000 with 4,096 words, QUERY 0x400000/48 bytes, REPORT 0x500000/24 bytes, EVENTS 0x600000/49152 bytes and inherited STACK 0x800008. Both states have 48 backing bytes/44 live bytes, distinct guards and slack poison. Every complete guarded interval must be asserted disjoint. No imported global/class/old-instance map is modified. Select the bank by actual call argument; do not conflate same-labeled regions with the selected bank.

The independent witness exposes `run(machine)` and imports only standard-library primitives. It does not import the compiler, Plan, emitter, decoder, auditor, old witness or a reference oracle. Its literals below precede implementation. Every selected API call snapshots and preserves the peer bytes and must perform no peer read or write, including same-value writes, in these non-aliasing finite scenarios. Check guards/slack and full output tails. Rejected/zero requests preserve every external byte and have no private import/DAG/FP/publication effects; malformed event tails are fully preflighted before payload/application.

Positive scope: ordinary and direct-event calls at 64 and 4,096 frames; one whole 4,096-frame event call versus 64 rebased 64-frame chunks in the same dual-bank machine; a short alternating lifecycle; and selected zero/late-invalid event requests. New positive event lists have at most eight triples, matching C072. Historical 4,096-events/one-frame proof remains separate. Keep at most 512 calls, 500,000 steps/call and 5,000,000 steps/campaign. Static step estimates are hypotheses until actual measured counters pass. Reuse the exact C065 577-site admission as a prerequisite; it does not become new site coverage.

Starting quiet 0 and parameters on=`3f800000`, off=`40000000`, the exact ordered eight-event timeline is:

| Absolute frame | Parameter index | Raw word |
|---|---|---|
|0|0|`80000000`|
|0|0|`7f812345`|
|63|1|`ffc54321`|
|64|0|`00000001`|
|2047|1|`7fc12345`|
|2048|0|`ff812345`|
|4095|1|`7f800000`|
|4095|1|`ff800000`|

Frame 0 reports `[1,7f812345,40000000,0]`. Frames 1–62 retain those tokens with flags 3. Frame 63 tokens are `7f812345/ffc54321`;64–2046 are `00000001/ffc54321`;2047 is `00000001/7fc12345`;2048–4094 are `ff812345/7fc12345`;4095 is `ff812345/ff800000`. All nonfirst flags are 3; final quiet 1 and report `[3,ff812345,ff800000,0]`. Both overwritten event stores at 0/4095 must appear in order. First-frame raw quiet seeds 0/1/2/80000000/ffffffff imply flags 1/3/3/3/3 if used; later flags 3. Never infer those hidden first-frame facts from a long-block final report.

Chunk 0 local events are `(0,0,80000000),(0,0,7f812345),(63,1,ffc54321)`; chunk 1 `(0,0,00000001)`; chunk 31 `(63,1,7fc12345)`; chunk 32 `(0,0,ff812345)`; chunk 63 `(63,1,7f800000),(63,1,ff800000)`; all other chunks empty. Chunk-end reports are c0=`[3,7f812345,ffc54321,0]`, c1–30=`[3,00000001,ffc54321,0]`, c31=`[3,00000001,7fc12345,0]`, c32–62=`[3,ff812345,7fc12345,0]`, c63=`[3,ff812345,ff800000,0]`. Zeros between 0/1,31/32 and after 63 preserve the old report. Check every frame, including chunk 0's first flags 1, rather than only endpoints.

Alternating lifecycle (16 requests): prepareA, prepareB, setA.on=`7f812345`, setB.off=`ffc54321`; A:event1`[(0,off,00000001)]` -> `[1,7f812345,00000001,0]`; B:ordinary1 -> `[1,3f800000,ffc54321,0]`; A:reset ->quiet 0/report 0/parameters preserved; B:ordinary1 ->`[3,3f800000,ffc54321,0]`; A:zero0 unchanged; B:release only invalidates magic; A:ordinary1 ->`[1,7f812345,00000001,0]`; B:ordinary1 invalid-header/no-store; A:ordinary1 ->`[3,7f812345,00000001,0]`; B:prepare restores defaults/quiet 0/report 0; A:zero0 unchanged; B:ordinary1 ->`[1,3f800000,40000000,0]`. Verify peer bytes and trace absence after every request.

For every successful positive block verify all frame marks, selected current raw reads, five DAG words, four captures, quiet commit and exact output address/value. Validate ordered complete list preflight, each payload read once at its frame, duplicate application order, complete MXCSR save/configure/restore and final audio→restore→public quiet/report publication. Use all four admitted caller modes across the finite matrix. Keep trace processing linear. Reports retain bounded count/digest data and actual first/boundary/last observations, not all full traces or thousands of duplicate frame rows. Stable trace digest encoding must be documented by the implementation. Predeclare a small set of causal controls; decoder/structure/prerequisite/budget failures cannot masquerade as semantic refusals.

This establishes finite interpreted-machine scope only. No generated DSP, physical two-instance host isolation, broad arithmetic, performance, production/V001 lifecycle or full Legacy18 cell is claimed. Later normal-host validation needs an independent semantic fixture, observable one-frame prefix, exact reviewed admission/plan and fresh usage/resource checks.
