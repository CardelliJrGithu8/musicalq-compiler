# C004: resolve batch timing and order effects

Declared before execution on 2026-10-01, from code base f5bb29a. C003 established selected block correctness but its 100 ns timing granularity produced many zero durations, and native decay/recurrence at 4096 frames reversed apparent benefits in some round/order strata. Those samples and their conclusions remain unchanged. This experiment changes measurement, not generated code or language semantics.

## Questions and possible rejection

**Resolution:** can fixed batches of checked callbacks yield intervals sufficiently above the observed clock/control floor for a useful average-cost comparison? Admission requires no zero tick/block batch intervals and every arm's median in each round/order stratum at least 32 × max(1, the run's empty-clock p95 ticks). Thirty-two ticks limits a one-tick quantization effect to about 3.1% at that floor; this is an instrument admission rule, not a confidence interval. Failure leaves a case unresolved rather than manufacturing a speedup.

**Repeatability:** does a block advantage survive balanced order, rounds, A/A controls and a same-processor repeat for the previously suspicious native cases? A conditional meaningful advantage requires every paired block/tick stratum median below min(0.95, 1 - 2e), where e is the largest absolute distance of either A/A control's stratum median ratio from 1 in that case. Five percent is a declared development decision threshold, not a universal engineering law. A reversal, excessive A/A spread or failed resolution rejects this acceptance condition. Record all results, including no advantage.

**Correct computation:** prior to timing, execute the complete batch horizon in tick/block modes and compare each output and every callback-boundary state with the existing evaluator. The evaluator shares the Plan and hardware, so this is a differential gate, not new independent frontend proof. For decay, verify all outputs and boundary states remain normal throughout the measured horizon; repeated zero-state calls would answer a different question. Preserve the already committed independent analytical conformance tests.

## Fixed protocol

| Variable | Declaration |
|---|---|
| Source/backend | Existing gain, decay, recurrence; native and LLVM O3 from identical semantic Plans |
| Frames/callback | 7, 63, 127, 4096 |
| Consecutive calls/batch | 512, 256, 128, 16 respectively |
| Frames between resets | 3584, 16128, 16256, 65536 respectively |
| Defaults | 48 kHz, no events, original parameter/state defaults, strict f32 FTZ/DAZ |
| Comparisons | Tick/block, tick/tick control, block/block control |
| Budget | Three rounds × 64 pairs/comparison; 32 warmup pairs/round |
| Pair order | Balanced AB/BA, parity reversed each round; order retained per record |
| Reset/cache condition | Reset each arm immediately before its own batch, outside its clock interval; no reset in the timed loop |
| Clock | Raw QueryPerformanceCounter ticks and actual QueryPerformanceFrequency; no overhead subtraction |
| Included | Repeated complete checked Instance::process calls and harness loop bookkeeping |
| Excluded | Build/load/query/allocation, reset, correctness, recording, serialization and output consumption |
| Instrument controls | 1024 empty-clock records; exact count/frequency/CPU endpoints retained |
| Machine policy | Benchmark thread only pinned; existing priority/power/system affinity unchanged; previous thread affinity restored and checked |

These are average costs over a declared batch. Batch p95/p99 describe aggregate intervals and are not individual callback latency tails. Batches also change dispatch history and cache/state conditions relative to C003; comparing their magnitudes directly as if only the clock changed would be invalid. State evolves across each batch, the input repeats per callback, and both modes get the same horizon and reset condition.

Pre-execution amendment (declaration revision 2): the first proposal used 256/32/16/1 calls. Source inspection and C003's approximately 700 ns LLVM gain4096 observation predicted failure of the new 32-tick admission rule with one call; the shorter gain batches were also at risk. Before any C004 execution, the fixed counts above replaced that proposal. There is no measured-result adaptation. The longest decay horizon is now 65536 frames: the ideal `.9995` recurrence is around exp(-32.8), still many orders above normal/subnormal range, and every actual rounded output/state is checked before timing. The full run performs approximately 702 million timed source frames plus warmup; it remains a fixed three-run budget.

Three bounded runs are permitted: (1) full 24-case suite pinned to its initially sampled allowed processor; (2) ambient native decay/recurrence at 4096 frames only; (3) repeat those two cases pinned to the exact processor recorded by run 1. Each run uses a distinct output directory and the same default sampling budget. Stop after these runs; failed instrument admission or inconsistent benefits are results, not authorization for indefinite tuning. Root and independent reviewer must accept source/protocol before running.

The ambient run is a diagnostic comparison. Different run times, scheduler conditions and possibly processors prevent attributing a change solely to affinity. CPU endpoint equality alone cannot exclude migration and return within an ambient batch. The pinned run checks recorded endpoints but does not establish exclusive-core execution, fixed frequency, thermal stability or production scheduling. Refuse unsupported processor-group configurations rather than infer mask behavior. The explicit --cpu flag makes the focused pinned repeat a same-logical-processor observation; it does not identify physical core type.

## Primary API authority

[Microsoft QPC](https://learn.microsoft.com/en-us/windows/win32/api/profileapi/nf-profileapi-queryperformancecounter) returns counts; [QPF](https://learn.microsoft.com/en-us/windows/win32/api/profileapi/nf-profileapi-queryperformancefrequency) supplies a fixed boot-time frequency shared across processors. Pinning controls an experimental scheduling variable; it is not required to make these timestamps comparable. [SetThreadAffinityMask](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-setthreadaffinitymask) returns the prior mask and requires the requested mask to fit the process/current group. Restoration and the deliberately narrow single-group admission are inspected and executed separately from kernel correctness.

## Evidence and boundaries

Source: examples/batch_benchmark.rs. Raw outputs go under artifacts/development-C004 and are ignored bulk artifacts. Root records declaration/source/executable/module/data SHA-256, command logs, actual CPU/clock policy and an independent recomputation of raw summaries. New files must not overwrite C003 source/results. The compiler pin, runtime, native encoder and LLVM emitter remain unchanged in C004.

The independent analyzer tests classification with constructed negative controls for clock-floor failure, order reversal and excessive A/A bias. These test the measurement interpretation, not the actual native program. New benchmark code receives a release build and its entire horizon is executed before timings. Existing C003 byte/log/source integrity remains checked without rerunning unchanged compiler tests solely to increase totals.

If the measurement is admitted and native scratch traffic remains a useful target, the next bounded compiler prototype is scalar liveness/volatile-register allocation with the spill baseline retained, a pressure fixture and held-out source. C004 cannot establish a new optimization speedup, public aud_* integration, DAW loading, hard realtime or cross-platform performance.
