# C083: LLVM completion implementation; qualification runner failed

The maintained compiler adds Program-only `emit_llvm_completion_legacy` and `emit_llvm_completion_legacy_events`, returning IR after deriving Plan and certified Legacy layout. The event wrapper reuses existing segmentation and publishes four raw completion words after the final successful state copy-out. Independent source reviews accepted the implementation, test fixture, bounded runner and 289-input closure. Default/build/CLI refusals remain required; they have not yet been exercised by this new test campaign.

## Actual outcomes

| Work | Evidence |
|---|---|
| Containment smoke | All five methods passed in 1.500 s; success/nonzero capture, suspended assignment, deadline cleanup, lingering-descendant cleanup and a bounded-drain/primitive nested-file detector |
| Offline all-target build | Cargo returned 0 and emitted `build-finished: success=true`; stderr reports completion in 1m 12s. Forty compiler-artifact records include all six Rust examples. No examples or inherited test harnesses ran. |
| Overall campaign | FAILED: command orchestration waited for all Job processes to exit after Cargo had already finished, reached its 180 s deadline, then terminated a remaining child and verified complete cleanup |
| Selected emission integration tests | Zero executed; no LLVM IR/object qualification results exist from this attempt |
| Generated DSP | Zero links, loads or executions |

Cargo's primary PID was 60644 and its actual exit code was 0. The final pre-cleanup sample recorded one remaining Job process, PID 46292; its image identity was not captured. The evidence supports a lingering child, not an assertion about a particular compiler-server executable. Job peak committed memory was 464,416,768 bytes. Timeout elapsed time was 180.033853 s; cleanup and handle closure were verified. No available capture was discarded.

All five smoke records remain under `artifacts/development-C083/runner-smoke-01`. The command, raw Cargo streams, actual result and complete built binaries remain in `artifacts/checkpoint-C083-01` and `artifacts/build-C083-01`. `VALIDATE_FAILED_01.json`, `VALIDATE_POSTCHECK_01.json` and `ROOT_EXIT_01.json` retain the failed verdict. Source, usage and resource postchecks passed with no errors; this does not change the failed campaign verdict.

## Changed successor

Correct the command lifecycle in a fresh successor: observe primary completion, explicitly clean up any descendants, drain bounded streams and record the actual cleanup. Independently admit the retained successful build and exact selected executable before using them. Repeating the unchanged compiler build is unnecessary. Preserve this runner, accepted sources, all streams and failed roots unchanged.

The proposed successor must exercise the changed command layer using harmless controls, then run the selected retained Rust emission harness with fresh source/usage/resource admission. Object/machine/image/host and actual DSP gates remain separate. The new APIs are implemented and compiled; their new source/IR/object qualification is unfinished. The twelve finite DSP profiles and zero complete Legacy18 cells remain unchanged.
