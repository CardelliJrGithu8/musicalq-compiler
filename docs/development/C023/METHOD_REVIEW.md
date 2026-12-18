# C023 method review: cost of existing first-frame division reuse

Date: 2026-10-08. This is a source and method recommendation for a separate, bounded measurement campaign. It does not freeze numerical admission thresholds, authorize a default change, or report any executed C023 timings. Root owns the final declaration, source freeze and all compiler/native execution.

## Question and falsifiers

Ask whether C022's existing FirstFrame policy lowers the cost of the exact retained Poly workload relative to Legacy, separately at Interned O0 and O3 and at declared interval lengths. C022 established removal of eight mandatory divisions from the owned steady sample loop, while retaining 96 physical static division sites; Poly stack totals increase from 3,528 to 3,640 bytes at O0 and from 536 to 568 at O3. Carry lifetimes, control flow, register pressure, spills, layout and first-frame work can erase the saving. Static instruction counts do not specify elapsed time.

The one-frame interval is a useful falsifier: it has no later frame over which to amortize a reused result. A favorable long interval must not conceal an admitted short-interval regression. An unchanged Gain workload is another falsifier: no eligible parameter/sample-rate division exists, so a systematic policy-label effect there is a measurement/control effect rather than division reuse. Same-code A/A comparisons may reject an apparently attractive Poly result independently of its size.

Keep three separate outcomes: valid but adverse/no qualifying benefit; invalid or unresolved instrumentation/control conditions; and conditional benefit on the exact tested case. None implies default promotion. A campaign prevented by its quiet-machine gate is an informative retained outcome, not an invitation to relax the gate or run until a favorable result appears.

## What existing evidence requires

[C004](../C004/EXPERIMENT.md) replaced unresolved individual callback timings with declared batches. Its [results](../C004/RESULTS.md) show that passing clock resolution did not establish repeatability: identical LLVM Gain instances had a large A/A ratio, and a native recurrence advantage reversed across order/round/run strata. It follows that an instrument floor and a control stability gate must remain separate.

[C006](../C006/EXPERIMENT.md) added hard identical-path control admission, shared buffers, swapped context roles and forward/reverse/forward construction. Its [results](../C006/RESULTS.md) retain unstable controls despite those precautions. Eliminating generated Gain scratch accesses also produced a stable adverse case. Treat layout perturbation and pinning as bounded controls, not proof that confounding has been removed.

[C017](../C017/EXPERIMENT.md) concerns separate compilation stages, not processing cost. Its [results](../C017/RESULTS.md) preserve a favorable Poly16 duration with failed A/A controls rather than selecting a benefit. C023 should inherit the ordering of decisions, not its compile-time floor or numerical cutoffs.

Existing `examples/batch_benchmark.rs` and `examples/allocation_benchmark.rs` place checked processing and loop bookkeeping inside QPC intervals, with reset, construction, correctness checks and serialization outside. They measure no event segmentation. The new harness must state its own intervals precisely rather than copy a previous result's interpretation.

## Selected estimand and bounded shapes

Root has selected one primary estimand: average cost of complete checked `Instance::process_events` batches. Adding direct raw timing would broaden this slice without resolving a required prerequisite; C022 already supplies the generated-loop mechanism evidence. The chosen interval includes validation, event splitter bookkeeping, parameter writes, generated segment calls and harness loop bookkeeping. Offline loading/query/admission, allocation, source emission/compilation, resets, parameter initialization, output consumption/checking and serialization stay outside. Any status check inside the clock must be recorded as included.

This is not a pure generated-kernel estimate. In current `src/host.rs`, events are validated, then each distinct interior offset ends a generated segment before its parameter write; a duplicate offset performs another write without a zero-length generated call. The final positive segment follows. Record event count, distinct split offsets, zero-offset events, generated invocation count and the complete positive interval-length histogram. Event density alone cannot recover these quantities. Comparing costs across event shapes cannot isolate splitter overhead, because parameter/state trajectories and generated dispatch also change.

The selected matrix has six envelopes, each on Poly Interned O0, Poly Interned O3 and canonical unchanged Gain O3: eighteen cells. Root's final declaration freezes the actual sampling budget and thresholds separately.

| Callback frames | Positive interval stride | Interior events/callback | Positive generated segments/callback | Calls in the proposed 16,384-frame horizon |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 0 | 1 | 16,384 |
| 256 | 1 | 255 | 256 | 64 |
| 256 | 8 | 31 | 32 | 64 |
| 256 | 64 | 3 | 4 | 64 |
| 256 | 256 | 0 | 1 | 64 |
| 4,096 | 4,096 | 0 | 1 | 4 |

The counts assume one event at each distinct interior multiple of stride, no offset-zero event and no duplicates. They remain below the current 1,024-event capacity. Each callback's terminal carry ends, including no-event callbacks. The one-frame callback and the 256-frame stride-one event envelope have the same source-frame and generated-invocation counts but different checked callback/event counts; neither is interchangeable with the other.

The selected events alternate voice-zero pitch between 220 and 330; Gain alternates its parameter between 0.5 and 0.75 at the matched offsets. This deliberately tests changed parameter trajectories, rather than a pure splitter ablation. A parameter event to one voice ends the entire block invocation, so all eight source carries become fresh even if seven pitches remain unchanged. With an odd number of events, the final parameter persists into the next callback; the reference must reproduce that history exactly. Do not reinitialize parameters inside a timed callback/batch.

## Exact retained modules and nondegenerate work

The Poly comparisons should load the four exact C022 retained Interned DLLs, Legacy/FirstFrame at O0/O3, binding full DLL, descriptor, emitted IR, Plan dump, source and accepted machine/correctness receipts. Building a later equivalent-looking object would answer a different comparison. Bind actual module bases, export RVAs/function pointers, context and parameter storage, input/output addresses and alignments; a basename is not identity.

Poly defaults have `on = 0` and `velocity = 0`. Predeclare active notes for all eight voices, finite ordinary pitches and velocities, and the exact parameter initialization words. Determine slots from the bound Plan, not an unchecked convenient index. Retain the entire 64-state/37-parameter trajectory and finite, nondegenerate output evidence over the actual batch horizon. A silent steady trajectory or changed event history answers a narrower question and should not masquerade as active polyphonic processing.

For Gain, bind a source/Plan with no eligible divisions and independently require complete Legacy/FirstFrame emitted IR equality. Both labels use one canonical O3 DLL and identical function pointer, with separate contexts and deterministic nonzero input. Gain's own output/reference words remain matched to its event envelope. Policy metadata names do not establish code identity. O3 Gain screens machine/harness effects for both Poly levels conservatively; it is not an O0 layout/implementation control. Each Poly level therefore retains its own Legacy and FirstFrame A/A comparisons.

Load/query/validate all modules and prepare both context slots before timing. Build only the harness and any independently needed control artifact; no compiler production change is needed for this question.

## Pairing, control population and machine conditions

For each workload/optimization/envelope, retain Legacy/FirstFrame, Legacy/Legacy and FirstFrame/FirstFrame comparisons. Both A/A slots share their policy's canonical DLL/function pointer. Swap context roles across declared rounds and keep a common input/output allocation where safely possible. Reset each arm's state and restore its complete initial parameter words outside its own clock interval, then let the complete declared horizon evolve continuously. `Instance::reset()` restores state only; it does not restore parameters left by events.

Generate a balanced seeded randomized schedule before execution for case order, comparison order and AB/BA pair order. Retain the seed, algorithm/revision, generated schedule, actual sequence and chronology. Each round/order stratum must have its declared population; randomization must not accidentally remove an order stratum. Root's proposed two rounds of twelve balanced timed pairs have only six pairs per order stratum, so resulting medians are a conservative development screen rather than a sampling precision guarantee. Four warmup pairs do not supply extra timing replicates. Three fresh forward/reverse/forward construction processes hold CPU2 fixed and perturb layout in a bounded way; they cannot identify a causal layout effect. A/A failures reject their matched case; selecting pooled favorable strata would undo the control. The canonical Gain candidate/control must itself behave like A/A; a failure invalidates its matching shape's Poly inference, regardless of a favorable Poly ratio.

Require a quiet-machine preflight before entering timings and retain its raw readings, wall span, API success and independently computed decisions. Do not terminate unrelated programs or change system policies to pass. Compile/checking/research work by this team must be finished before quiet admission and suspended during the timing window. A failed gate ends that process before any warmup/timed candidate calls; this campaign has no gate retries. A future attempt needs its own documented scope under an unchanged or newly declared protocol.

The selected PDH gate observes both total processor usage and CPU2, addressing the fact that an aggregate average can conceal a busy chosen processor. With [PdhAddEnglishCounterW](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhaddenglishcounterw), paths are language-neutral; successful counter addition alone does not establish that its instance exists. Use the explicitly single-group CPU mapping rather than assuming `Processor(2)` means an arbitrary group/processor.

[Microsoft's collection procedure](https://learn.microsoft.com/en-us/windows/win32/perfctrs/collecting-performance-data) requires an initial collection and at least one second before the next for rate counters. Ten valid observation intervals therefore need a priming snapshot plus ten subsequent collections. Retain actual clock spans, each function return, each raw/formatted value and counter type. `Processor(_Total)` is an average across processors, not a sum.

[PdhCollectQueryData](https://learn.microsoft.com/en-us/windows/win32/api/pdh/nf-pdh-pdhcollectquerydata) can return success when one instance in a multi-counter query is missing. Check both counters' formatted [CStatus](https://learn.microsoft.com/en-us/windows/win32/perfctrs/checking-pdh-interface-return-values) separately; `PDH_CSTATUS_VALID_DATA` and `PDH_CSTATUS_NEW_DATA` are valid statuses. Invalid/API-failed, missing, nonfinite or negative values must not be substituted with zero or silently skipped. Counter unavailability is an inconclusive preflight outcome.

Process-name detection for competing compiler/test work is a heuristic: it has races and cannot detect all unrelated interference. State its exact name/population rule and retain observations; do not claim a complete machine census. Preflight cannot certify that every subsequent measured interval remains interruption-free or thermally stable. Bracketing observations outside timings may document changed conditions, but no post-hoc outlier deletion follows.

Pin only the benchmark thread to a declared allowed processor, using the existing narrow single-group model if retained. Preserve and verify the old mask on return. [SetThreadAffinityMask](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-setthreadaffinitymask) returns the old mask and requires the thread's selected processors to lie in the process mask. Leave priority/power policy fixed and recorded. Affinity does not establish physical core type, fixed frequency, thermal stability or exclusive scheduling.

## Timing and correctness gates

Use raw [QPC counts and boot-fixed QPF frequency](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps), retaining start/end counts and checked differences. QPC is a time counter, not a processor-cycle count. Pinning is an experimental scheduling control rather than a prerequisite for QPC comparability. Timer access cost and quantization both matter for short intervals; retain a fixed empty-clock population and do not subtract its measured duration from processing batches.

Root's final declaration should freeze a floor tied to the observed empty-clock distribution and a minimum count, applied separately to every matched arm/round/order/control stratum. It must also freeze a hard A/A stability rule and a meaningful-benefit margin that cannot be rescued by unstable controls. Prior values are development choices, not confidence intervals or universal error bounds. Choose them before producing timings; if the smallest Gain shape cannot meet the declared floor, retain that unresolved outcome rather than resize batches after inspection.

The proposed short common horizon deserves an explicit source/prior-evidence check against the absolute floor before freezing. C004's pre-execution declaration already anticipated sub-microsecond Gain O3 4,096-frame calls from C003 observations. A much larger new absolute floor may therefore make unchanged Gain no-event cells predictably unresolved, which would conservatively invalidate their matched Poly cells. The options are to accept that limitation, justify a different floor before execution, or predeclare a separate longer Gain horizon with complete correctness checks. Equal work across workloads is unnecessary for within-cell policy ratios; a different Gain horizon does prevent direct absolute-magnitude comparison with Poly. No result-dependent rescaling is appropriate.

Before timing, execute each exact full batch horizon for every retained policy/context against the persisted common reference, comparing every output, all state words at every callback boundary and all parameter words. Where the checked API hides interior segment state, do not claim those states were observed directly. The common evaluator shares Plan/hardware and is differential evidence, supplementing C022's independent primitive/recurrence controls. Reuse existing independent semantic receipts through hash validation; repeating unchanged compiler tests just to increase totals is unnecessary.

After each warmup/timed arm, check its final output buffer, complete state and parameters against that arm's declared horizon, outside clocks, before another arm can overwrite common output. A final-only check is narrower than observing every interior timed transition; state that limit. Keep output consumption observable to the host compiler, and retain enough results that a degenerate or skipped processing path cannot satisfy the gate. Preserve caller FP-mode restoration under the declared normal finite horizon without placing inspection in the timed loop.

An independent analyzer should reconstruct schedules, pairing, counts, identities and raw duration ratios, then classify floor, control and benefit gates in that order. Constructed negative controls should cover zero/negative or malformed counts, wrong populations, order/round reversal, unstable A/A, missing envelope/data identity, altered schedules, boundary conditions and a failed repeat. A separately frozen reader reviews actual retained data without invoking compiler tools, DLLs or producing summary functions.

## Reporting and development decision

Report O0 and O3 separately, all declared interval/event envelopes and all admitted/rejected strata. Distinguish a median of paired ratios from a ratio of median durations. Normalize aggregate time per source frame, generated interval and checked callback only with their actual declared counts; those units answer different questions. Preserve absolute batch times, matched ratios and worst admitted/rejected strata alongside any summary.

Batch p95/p99 describe aggregate batch durations. Dividing those values by callback count does not recover individual callback tails, and no hard realtime/deadline bound follows. The campaign does not measure compile/setup amortization, DAW/KEEL hosting, listening, contention resilience or cross-platform performance.

Valid favorable Poly cases justify a narrow opt-in observation on these exact modules/envelopes. They do not justify scheduling derived operations, removing volatile reads, sharing across calls, enabling approximate math, changing pin/admission policy or promoting defaults. Valid adverse short intervals may argue for keeping selection explicit, or for a separately declared future implementation experiment. Invalid controls require an unresolved report and a new bounded diagnostic, not extra favorable repetitions of C023.
