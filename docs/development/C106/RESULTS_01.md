# C106 selected MathVoice workload correctness

Status: C106_SELECTED_WORKLOAD_CORRECTNESS_ACCEPTED

The unchanged C102 four-voice source and both frozen musical event schedules now pass actual default internal LLVM execution through the existing prepared host. Every output word and callback state/parameter boundary agrees with the separately structured source fixture and existing Plan evaluator. All three block partitions agree across each complete fragment. This is finite workload correctness, with no performance, listening or production-host claim.

## Implemented path and exact inputs

The [standalone harness](workload_correctness_01.rs) reuses the pinned frontend, `Plan::lower`, module descriptor, `reference::Evaluator` and `host::Instance` APIs. The [two-phase launcher](c106_validate_candidate.py) composes the accepted C105 source/structural admission and the existing C097 suspended-Job helper. There is no new VM, host, language/module ABI, production dependency, compiler optimization or default change.

The emitted DLL remains the exact C10418,432-byte artifact, SHA256 `52924114c99b4d3d3679a55e99fce128543acc2a105db271afa0043873008347`, admitted by C105. The harness embeds its bytes and compares a held readonly file before the existing loader opens it. Fresh compilation and Plan lowering inside the correctness child reproduce the complete C1045,424-byte descriptor and Plan dump. Actual shape remains313 values,331 context words,17 parameters and16 typed state words, with FP mode40896 (`0x9fc0`) and no input/tables/delays/completion.

One fresh Rust build uses the held C101 compiler and pinned C098 frontend libraries, without Cargo or library rebuilds. It retains the existing x86-64/debug/unwind flags and changes only four harness/name/output argv tokens plus the declared pool environment entries. Actual outputs are:

| Build artifact | Bytes | SHA256 |
| --- | ---: | --- |
| `c106_workload_correctness.exe` | 1,768,448 | `5808fc4ab14ec44fc54eeca9385a3764bc8e73486fb988343a227a972db4a8c2` |
| `c106_workload_correctness.pdb` | 21,696,512 | `095f72d570540ef17c142e5b096e3d86440eae1b8acd12e752c0c1647e82cad8` |

The independently accepted [build review](../../../artifacts/development-C106/BUILD_DATA_REVIEW_01.md), SHA256 `394c6dbca6f7da292d2b4a1a12bd5d726b45f9fc0443fe0e18e7018a1af14ca2`, binds the actual receipt, clean postcheck, source freeze and executable before correctness. Build stdout/stderr are empty; cleanup verifies after terminating the remaining compiler descendant. The subsequent correctness child has natural verified cleanup,1,985 stdout bytes and empty stderr. Both commands exit zero. Their3.04657400000724 /4.57870099999127-second operational intervals include helper/capture work and are not DSP benchmark results.

## Actual finite matrix

Both48kHz mono roles use16,384 absolute source frames and21 ordered parameter events. Full source-default state and all17 role parameter words reset between scenarios and carry within each scenario.

| Block size | Callbacks per role | Source frames per role |
| --- | ---: | ---: |
| 64 | 256 | 16,384 |
| 256 | 64 | 16,384 |
| 4096 | 4 | 16,384 |

Six scenarios complete648 checked `process_events` calls and98,304 source frames, with126 submitted events. Half-open assignment retains last-sample events, adjacent-block changes and duplicate same-frame writes in their declared order. Rest/reactivation holds persistent state as specified. All98,304 native output words match the admitted role transcript; all648 boundaries match their16 typed state and17 parameter words. Final full-fragment output/state/parameters agree across all three partitions.

Before the first DLL load, two source-oriented traces perform32,768 finite source steps and two existing evaluators perform32,768 ticks. All required per-frame output/state/parameter words agree in the harness. This is separately structured finite source evidence plus shared-Plan differential evidence, rather than two independent compiler implementations or an ideal mathematical/perceptual oracle.

All six caller MXCSR words `[0x1f80,0x9fc0,0x3f80,0x5f80,0x7f80,0x9fe5]` survive every assigned normal callback unchanged. The complete harness caller word is0x1f80 before and after the workload. These observations retain the declared FTZ/DAZ target policy; they do not establish arbitrary floating-point environment or cross-target identity.

One successful prepared load implies one generated query entry. The existing host's nonempty event-segment rule implies752 generated block entries:272/81/21 for development and274/82/22 for evaluation. These are explicit inferences from successful normal host paths, not raw-entry instrumentation. The tick export, emitter, artifact builder and benchmark are not invoked.

## Raw evidence and three reader controls

[OBSERVATIONS_01.json](../../../artifacts/checkpoint-C106-01/correctness/OBSERVATIONS_01.json) retains2,849,332 bytes, SHA256 `06f42feace9f9504844f85a8e5728004ae1f04d9fde77dab0c7061d277b23217`: role inputs, complete source/reference/native output timelines, final oracle state/parameters and every actual/expected native callback state/parameter boundary. The exact1,985-byte report, SHA256 `7b0f00c84da7932b717bd767f2cf6adb260315bb6a2c1a3bb6705051ef7d5ef8`, equals stdout byte-for-byte.

The new reader first accepts that complete population. Three copied-observation controls then flip exactly one finite output bit, one I32 state bit and one parameter bit. Each reaches its own exact comparison refusal. Compact records retain the original immutable payload binding, sole leaf path, before/after word, deterministic copied semantic JSON hash, actual uncredited exception and later causal verdict. The complete original observations remain unchanged; the controls add no host, reference or DSP calls.

The source-only initial reader candidate and notes remain preserved before the control extension. The first freeze also remains byte-exact: an optional closure-review inclusion check observed that the independent review arrived just after freeze creation. The successor adds that real review and the preceding freeze before operational acceptance. No producing attempt used the first freeze, and neither actual build nor correctness required a retry.

The root's separate data-only check rejoins every native output and callback boundary, independently derives active/rest frame counts and integer count/seen/gate transport, verifies377 fully resting callback phase holds and reconstructs all three control hashes/causes. It calls no compiler, validator, evaluator, host or floating-point DSP model. The separate [independent actual-data review](../../../artifacts/development-C106/ACTUAL_CORRECTNESS_DATA_REVIEW_01.md), SHA256 `7b8b7de57c7c32b21a04b4a84dfd821c1f32669c71f58b0518065f101c1da741`, accepts the raw data and process/source/resource/usage joins with no findings. The harness's1,114,112 internal oracle-word comparison count is corroborated by source and formula; per-frame oracle state vectors were not retained, so the offline review does not claim direct raw comparison of those vectors.

## Admission, resources and remaining work

[SOURCE_REVIEW_01.md](SOURCE_REVIEW_01.md), SHA256 `22298d21b26b8d7b9173f3333d50b8fe4542ecacaa730e4abacf84a0820e7fd6`, accepts the final43,014-byte freeze, SHA256 `2f9897d7d185da1e75f36c6911779c9ec5f4b9cd237e12097d7e3b085ddf833f`, and the48,291-byte launcher, SHA256 `c3673b15b96925da33fd5592a3409db5d79d7a662c0650965e5270d1bf444687`. Actual C105 structural admission, full closure and build-data review remain prerequisites, distinct from this finite execution result.

The successful [correctness receipt](../../../artifacts/checkpoint-C106-01/run/RECEIPT_01.json), SHA256 `8e133b761b0f71f1e85d47a7cf592519745125bd44e3c1be823cce42da72825d`, has a clean [postcheck](../../../artifacts/development-C106/CORRECTNESS_POSTCHECK_01.json), SHA256 `508cfb9b30a9103d97d24fedd5c3f1e81d2689be6d5990efe8bf649f59aafec0`. Build usage ages are4/42 seconds and correctness ages6/55, with distinct actual contexts after the accepted build, reset1793382055 and no percentage floor. All preflight/launch/final source, inherited retention/closures, storage/RAM/commit/Git and cleanup checks pass.

Final observed free C is91,479,625,728 bytes against81,695,043,485 required. The new output/source/evidence charge is4,702,615 bytes within16 MiB; build artifacts total23,464,960 within64 MiB and final temporary storage is empty within16 MiB. Later review/results/checkpoint files remain charged. Inherited caps, retained occupied margin, full64 GiB contingency and all earlier adverse evidence stay preserved. Same-process content reuse requires unchanged namespace/device/inode/size/mtime; it does not grant cross-process cache or hostile-restoration guarantees.

This adds a separately named default LLVM MathVoice workload qualification. The canonical legacy inventory remains eighteen selected finite profiles and zero complete Legacy18 cells; it is not expanded by relabeling this corpus. No Native-backend/public-module/in-place/other-rate extension, arbitrary alias/write-footprint proof, DAW/KEEL integration, listening, callback-tail or production-host result follows. The next step is a separately frozen useful default profiling pilot, followed by an evidence-selected legal optimization and matched validation.
