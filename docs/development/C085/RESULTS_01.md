# C085: corrected admission method passes

The sole source repair adds range `[0,1]` to the two-step parameter and renames the compound case `ranged-stepped-control`. Its default remains `1.0`. Frontend metadata verification succeeds; both explicit LLVM completion APIs reject this legal metadata at the intended completion-specific eligibility gate. Compiler and frontend implementations are unchanged.

The pinned direct `rustc --test` command links the two exact retained normal libraries and compiled CLI. It exits 0 in 8.896122 seconds, with one remaining Job descendant terminated and cleanup verified. The corrected test harness exits 0 in 1.908667 seconds with **1 passed, 2 filtered out**; its own reported test duration is 0.84 seconds. These are command observations, not compile-performance benchmarks. Both commands have no timeout, overflow or handle-close error.

The exact test selection is `--exact c083_program_only_eligibility_and_closed_defaults --test-threads=1 --nocapture`. Its saved scope and raw records establish:

- 24 Program/API refusals across twelve causes, including the corrected ranged-and-stepped case for ordinary and event APIs.
- 27 factory refusals and three unchanged default-path refusals.
- Three LLVM CLI refusals with the existing regular-file output barrier preserved.

There is no Cargo invocation, compiler-library rebuild, replay of the two passing emission methods, repeated sixteen-object compilation, or generated-DSP execution. C084's completed eight original IR profiles, 68 structural controls, sixteen objects, six complete ordinary IR/object comparisons and eight None IR comparisons remain usable at their recorded scope. C083 and C084 remain failed overall campaigns with their original sources, binaries, streams, wrong-cause fixture and verdicts intact.

Final checks verify all 302 current source/tool bindings, the sole historical source alias, C083's 462 retained files/909,500,430 bytes and C084's 494 retained files/4,203,084 bytes. Usage remains ordinarily allowed, age 93 seconds at final check, reset `1793293898`, with no percentage floor. Actual resource checks pass; the new test build is 27,857,408 bytes under its 64 MiB cap, temporary output is empty, and all inherited holds remain. No generated object, image or runtime gate is weakened.

Raw commands, environment, streams, results, executable identity, receipt and final checks are under `artifacts/checkpoint-C085-01` and `artifacts/development-C085`. [The reuse manifest](REUSE_INPUTS_01.json) and [source review](SOURCE_REVIEW_01.md) bind inputs and permitted scope. The next executable development slice is structural and finite machine-semantic admission of the six retained canonical LLVM event objects. Linking, host admission and bounded DSP execution remain subsequent gates. Runtime coverage remains twelve finite profiles and zero complete Legacy18 cells.
