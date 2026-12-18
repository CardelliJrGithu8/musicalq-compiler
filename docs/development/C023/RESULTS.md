# C023 results: verified horizons, quiet admission rejected

Date: 2026-10-08. Producing outcome: **INCONCLUSIVE_QUIET**, attempt-01. This is a completed diagnostic implementation and numerical qualification; the performance question remains open. No elapsed processing measurements, speedup, regression, A/A stability or default promotion are established.

## Implemented diagnostic

The new `examples/interval_benchmark.rs` calls the existing checked `Instance::process_events` path with eighteen fixed workload/envelope cells. It loads the four exact C022 Poly Interned Legacy/FirstFrame DLLs at O0/O3, plus one canonical unchanged Gain O3 DLL shared by both policy labels. It creates twelve distinct live contexts, activates all eight Poly voices, restores every initial parameter and state outside each arm, and uses shared per-cell audio storage. No compiler, host or generated audio module changes.

The six shapes are (callback frames, event stride): (1,1), (256,1), (256,8), (256,64), (256,256) and (4096,4096). Interior events change voice0 pitch or Gain at positive multiples of stride; parameters persist between callbacks. The horizon is 16,384 source frames per Poly arm and 1,048,576 per Gain arm. A separately authored reader reconstructs complete Gain outputs from literal dyadic tables. Poly output and complete typed state/parameter comparisons remain supplementary shared-Plan differential evidence, with C022's independent numerical controls preserved.

The source-reviewed instrument declares randomized balanced pairs, separate same-code controls, fresh forward/reverse/forward processes, CPU2 affinity restoration, positive QPC intervals, duration floors and exact rational interpretation. The measured quantity would be complete checked batch average, including event dispatch and loop bookkeeping. Source review and constructed controls establish the instrument's declared behavior; without admitted timing they do not establish its empirical resolution or control stability.

## Actual attempt

The release example builds successfully from the frozen sources. The untimed verify worker passes all eighteen complete horizons, comparing every native output word and callback-boundary state/parameter word for all four contexts per workload. Run0 repeats the same complete checks before publishing its atomically bound readiness record. Each process executes 25,952,256 generated source frames during these checks; combined preparation executes 51,904,512. These are repeated numerical observations over three retained workloads, not independent performance samples. Final affinity restoration/readback passes in both workers.

The parent then collects ten PDH rate observations after one priming collection. QPF is 10,000,000 Hz; retained QPC endpoints span 10.0088223 seconds. Both English counters return successful calls and valid per-counter statuses, query close succeeds, one processor group is reported, and the known build/test process observations are empty. The load values themselves fail admission:

| Quiet observation | Total processor load | CPU2 load |
| --- | ---: | ---: |
| Minimum formatted sample | 3.3729% | 1.6768% |
| Maximum formatted sample | 16.1365% | 29.7479% |
| Samples at or above 10% | 4 of 10 | 8 of 10 |

All twenty formatted observations, function returns, counter statuses/types and raw clock endpoints remain in [quiet-0.json](evidence/attempt-01/quiet-0.json). These are Windows formatted utilization observations; the campaign does not independently derive utilization from raw PDH CPU counter values.

The parent publishes the abort token bound to exact ready bytes. The worker retains its complete prepared module/reference/address/schedule manifest and zero-work abort receipt, restores its original affinity, and exits with the expected rejection. It produces no go token, result population or pair-progress file. Runs1/2 do not start. No quiet retry, CPU change, relaxed limit, unrelated-process termination or favorable retiming occurs.

| Retained qualification | Result |
| --- | --- |
| Frozen source files | 172, including all 163 unchanged C022 source identities |
| Archived artifacts / C022 durable evidence files | 385 / 161 |
| Tool identities / command receipts | 12 / 9 |
| Root constructed analyzer controls | 12 groups; three reconstructed schedules |
| Independent constructed interpretation / path controls | 23 / 12 groups; three reconstructed schedules |
| Independent bound immutable identities | 12,688 |
| Full-horizon native checks | 18 cells in each of two fresh processes |
| Completed timing processes / warmup pairs / recorded pairs | 0 / 0 / 0 |
| Repeatability decisions | All twelve Poly cells INCONCLUSIVE_NO_COMPLETE_CAMPAIGN |

The predecessor's historical validator passes, and its complete evidence remains immutable. No unchanged compiler regression suite is rerun merely to increase totals. The current release CLI still has C022 SHA-256 `7a6651e52500be1359294bdc06a712cb55253e1a716a1f22e94281459d1842c4`.

## Preserved independent-reader failure

The original frozen reader fails its workspace confinement check on Rust's canonical local-drive `\\?\C:\...` spelling before numerical/reference parsing. Its source, archived copy, complete log and failure status remain intact. Log SHA-256 is `eacb1e5ac76fe3a3c21dcaec633f53879a242cbdd7771545658f079e54d471fb`.

A separately authored nested reader amendment normalizes only supported local-drive path spellings before the unchanged workspace/run confinement and raw-byte checks. It requires an explicit accepted freeze hash, retains unsupported-device/UNC and confinement rejection controls, and binds the original failure. This is a read-only correction; the producer, accepted source archive, native observations, quiet limit and zero-pair outcome remain unchanged. No native retiming follows a reader failure.

The amended replay passes. It independently reconstructs both complete eighteen-cell preparations, literal Gain output/event/parameter histories, typed Poly reference extents, descriptor/PE export and actual module/context/address bindings, randomized schedules, exact quiet admission and all twelve unresolved campaign decisions. It binds 12,688 durable identities, including the unchanged original reader and failed log/status. Twenty-three independently constructed interpretation groups and twelve path-view controls pass. This establishes retained-data consistency and admission rejection; it supplies no missing timing samples.

## Identities and limits

| Identity | SHA-256 |
| --- | --- |
| [Producing validation](evidence/validation.json) | `24b803529498252457d1acf494c0f9004be264635d7609d58b77e48e50f8d8aa` |
| [Independent receipt](evidence/independent-review.json) | `79bab297c1e41d3a718d66daf549ec3ad9d59dc30efc17135d947abb4a9df64c` |
| Frozen harness source | `60e46ed52804be756656e2c7f648056e9cfd97a137e87a3df2562af14930d2fa` |
| Built diagnostic executable | `bc7ccf5a347b7303d52370e46166a0ac593fe215f734a4cedbd1cf9374f3e8ed` |
| Frozen independent reader | `aca97fc9396bd5f88b904ebebc541bb8a6d373e101d329a505ec42f300e98fea` |
| [Reader amendment freeze](evidence/reader-repair-01/freeze.json) | `c8c81226988f39a279985ebf1bc7e457eb51bea9835e876b2afd6e920c7c2eae` |
| [Reader amendment run receipt](evidence/reader-repair-01/run-receipt.json) | `bf9905649522bb9b6886474c2aec844ae4545481de3044590d97df579571c62f` |

Hardware queries report Intel Core i9-14900HX, 24 cores/32 logical processors and Windows11 Home build26200. This is recorded machine metadata, not proof of CPU2 physical-core type, fixed frequency, exclusive execution, thermal stability or absence of later interference. Process-name detection remains heuristic.

C022's eight removed mandatory steady-loop divisions and larger stack remain static mechanism/cost evidence. C023's numerical checks do not select a faster policy. FirstFrame stays explicit/default-off; public/Native paths, frontend revision `63963bbcaf10b6cf01e1df1909239981d4a192a1`, numerical policies and admission remain fixed. Compile/setup cost, individual callback tails, contention, cross-platform behavior, listening and DAW/KEEL hosting are unverified here.

The next cost step is a separately frozen successor using this unchanged protocol on a machine that passes quiet admission. Preserve this failed gate as negative evidence. It supplies no reason to alter the implementation or its numerical scope. The frozen recorder's existing final receipt rejects only at publication; a successor must add an early receipt guard before execution, as documented in [README](README.md). Rollback of this diagnostic requires removing only its new example/scripts/docs; C022 behavior is unchanged. Local recoverable checkpoints are recorded after independent retained-data closure. No remote or publication is configured.

Local code/evidence checkpoint `cc42449b61474f78f29a5c474d7dd3e5d5174d8a` passes `--require-independent-review --check-git-head`. The exclusive retained validation log has SHA-256 `6d1a3ac29ec277668f8581fe502d4ac00efe4ae8c8628af73d5631208a816658`. The separate [delivery receipt](evidence/delivery.json) binds that checkpoint, original/failed/amended readers, unchanged CLI, diagnostic executable, physical documentation and exact previous handoff preservation. The follow-up changes only delivery documentation; the frozen source and observed data remain intact.
