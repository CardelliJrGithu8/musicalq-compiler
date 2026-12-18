# C083: Program-derived LLVM completion events

Implement the next roadmap slice on parent `00a58ca1b8c8f1d7fec5b780cdafa1f1f29f978c`. The preceding turn made progress by integrating the supplemental master/roadmap at that checkpoint. The roadmap's LLVM event-completion work is still unfinished.

The new `emit_llvm_completion_legacy` and `emit_llvm_completion_legacy_events` APIs accept a frontend Program and return LLVM IR, deriving the semantic Plan and certified Legacy layout internally. They require a completion declaration and retain input/table/certificate/stack restrictions. General builders, CLI, other storage/options and Native emitters keep their current admission rules. The frontend remains pinned/read-only.

Reuse the existing completion body and ordinary wrapper/query leaves. Share the current event scheduler without changing its None path. Import state once, process positive event segments with state continuity, copy ordinary state out and publish four raw report words only after the final successful segment. Zero/rejection paths preserve public observations. Object generation is qualification work, not part of these pure emission APIs.

## Evidence before edits

[INTAKE_01.json](INTAKE_01.json) binds 92 byte-exact source/test/manifest/document copies and their logical-path aliases under `artifacts/development-C083/source-before`. It also binds 16 retained C036 baseline files: six complete ordinary completion IR/object pairs and four None public IR files. None baselines use their actual producing Pulse source. Original ZIP, sealed C082/earlier evidence, retained source-only C080 proposal and failed attempts remain unchanged.

## Qualification order

1. Independently review the maintained source, test fixture and bounded runner; bind current source and exact tool/configuration identities before execution.
2. Check fresh ordinary usage/reset/time and resources with no account-percentage floor. First verify the new Job containment using small trusted Python controls, including descendant cleanup; these are not DSP programs. Use one offline locked all-target compile; include the six Rust examples as compile-only targets. Run only explicitly selected emission/structural integration tests, never inherited DSP tests.
3. Test Program-only admission/refusals, exact ordinary/event export sets, final-segment raw publication, changed-IR causal controls, preserved defaults/LLVM CLI refusal and complete retained IR/object compatibility.
4. Compile Incoming, Computed, Latched and exact-dyadic arithmetic ordinary/events IR at O0/O3: sixteen objects. Inspect actual symbols, undefined helpers, disassembly and unwind. Installed Clang supplies IR validation; `opt`, `llvm-as` and `llvm-dis` are unavailable and are not planned commands.
5. Independently review actual retained data and record limitations. Source/IR and compiler/tool execution do not admit the generated object instructions, linked images or host. Those gates and fresh execution checks are prerequisites to any later bounded generated-DSP validation.

## Resource and containment policy

Retain C082's 94,006,515,645-byte free-C requirement, its predecessor caps/holds, 190 protected build files/six roots and 64 GiB contingency. Add a fresh 2 GiB build cap, 64 MiB output/evidence cap and 64 MiB temporary cap: 2,281,701,376 bytes of new capacity. The new free-C minimum is 96,288,217,021 bytes; D remains 4 GiB. These are accounting gates, not a filesystem reservation or measured peak allocation. Source snapshots and baseline copies are charged to the new output pool; no old build tree is modified or reused for output.

New roots are `artifacts/build-C083-01`, `artifacts/temp-C083-01`, `artifacts/development-C083`, `artifacts/checkpoint-C083-01` and `docs/development/C083`. The output pool covers the latter three plus the new runner/test sources. Compilation is single-job and nonincremental. The runner must bound each command to 180 seconds, capture each stdout/stderr stream to 2 MiB, contain descendants in a kill-on-close Windows Job and check cleanup/resources. Preserve command records, available streams and failures before verdicts; do not retry an unchanged failed campaign.

C083 additionally requires 8 GiB of available physical RAM and limits aggregate Job committed memory to 4 GiB. These are new prospective controls, not inherited C075/C082 memory claims. Record RAM and process working-set/private-byte observations. Nested compiler/CLI streams write directly to retained files and are polled for the 2 MiB bound before reading them into memory; polling can overshoot a stream threshold, while the Job/disk limits provide separate containment. Record the actual interval and any overflow rather than claiming a strict byte-exact write ceiling.

No generated-DSP execution, link/load, timing, production host or Legacy18-cell completion is authorized by this source/emission qualification alone. Runtime follow-on must cover transactional invalid final events, raw Bool/token discriminators, whole/rebased partitions and exact-dyadic arithmetic after object/image/host admission.
