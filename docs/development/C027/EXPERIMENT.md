# C027: deterministic LLVM objects and compiler relocation

2026-10-08. **SOURCE-ONLY PROPOSAL; NOT ACCEPTED; NOT EXECUTED.** Root owns implementation and producing execution in a managed isolated compiler Git worktree created after the final negative C026 checkpoint. This document grants no producing acceptance. C026 remains failed; its three closed namespaces, declarations, archived sources and raw artifacts remain unchanged.

## Question and falsifiable prediction

Can the existing internal and public Windows x64 LLVM object paths emit deterministic zero COFF timestamps without changing generated code, relocation data, Plan, descriptor, DLL or numerical behavior, and can three fresh offline compiler builds reproduce the complete declared artifact matrix across separate source/dependency/Cargo locations?

C026's actual Gain LLVM O0 object changed only two timestamp bytes relative to its historical object: `1791496477` became `1791518094`. Its zero-timestamp gate rejected the current object, and its declared whole-object equality was independently false. The source review's zero-timestamp assumption was wrong. C026 did not build relocated compilers or complete the matrix. The retained failure and diagnosis are prerequisites, not successful baseline qualification.

LLVM 22.1.8's driver defaults incremental-linker compatibility on for the Windows MSVC target and honors the negative option. Its COFF writer chooses the current time when compatibility is enabled and zero otherwise. The proposed inference is that disabling that option for the existing nonincremental internal/public artifact paths will change only the ordinary COFF header timestamp field. Installed-tool output must verify that inference separately for both paths. [Pinned driver source](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.8/clang/lib/Driver/ToolChains/Clang.cpp#L2231-L2238), [pinned COFF writer](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.8/llvm/lib/MC/WinCOFFObjectWriter.cpp#L1034-L1040).

## Narrow implementation scope

The compiler source change is exactly two object-only argument insertions: add `-mno-incremental-linker-compatible` to the cloned argument vector for the LLVM `clang -c` invocation in `src/artifact.rs` and in `src/public.rs`. Add each after cloning `common`, before its object `run("clang", ...)`. Do not add it to either `common` vector, because each also feeds a separate `-S -emit-llvm` optimized-IR request. The public common vector retains its existing `-fomit-frame-pointer`. The option is explicitly declared by the pinned Clang source; its codegen state is passed to the MC backend. [Pinned option declaration](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.8/clang/include/clang/Options/Options.td#L5552-L5557), [pinned backend propagation](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.8/clang/lib/CodeGen/BackendUtil.cpp#L476-L477).

No LLVM emitter, optimization policy, floating-point policy, module identity/ABI, Native encoder/writer, frontend source, consumed language pin, original Cargo manifest/lock or toolchain file changes are part of this proposal. Existing internal and public DLL linking already declares `/timestamp:0`, `/noentry`, `/nodefaultlib`, `/nxcompat` and `/dynamicbase`. Keep those exact arguments and existing public storage, event and host contracts.

The pinned COFF writer retains its function-relocation rule independently of the timestamp branch. This is source support for unchanged relocation data, not evidence that the installed tool produced identical data. Require actual byte and parsed structural checks below. [Pinned relocation rule](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.8/llvm/lib/MC/WinCOFFObjectWriter.cpp#L1098-L1110).

## Required predecessor and source acceptance

Before any C027 producing entry, require the completed C026 negative checkpoint, with its final Git commit and physical source/evidence inventory fixed in the C027 declaration. Bind these unchanged files and hashes:

| Retained C026 prerequisite | SHA-256 |
| --- | --- |
| `FAILED_ATTEMPT_01.json` | `55c1584cb5bb7c583cb6ccbd7b9a84c1f651258e65bf8b101a3043f6a72f5103` |
| `FAILED_ATTEMPT_02.json` | `b417177306b180670d02e0455bfdf3f962568c14230a4b2b6f4e66a999947631` |
| `FAILED_ATTEMPT_03.json` | `6004226dbe7c5188cdce7c517881ea78ae4a9abb830788c26ef941e0814d558b` |
| `negative-review.json` | `c0ad666aac0d39edd76a73a857a6030a53d0b767b46aa25d15498802cf53d99d` |
| `independent_negative_reader.py` | `0884ddea377f66e93c8343fe9a7b2aa373c240edfa504e520594695c9f4c1244` |
| Original default-entry refusal record | `2ccf4681d9365de314d54908b3a3b1f8fd083fc3f7cc7d98bb45d1f7af6e0df7` |

Audit names above are under `docs/development/C026`; the refusal record is `artifacts/development-C026/recovery-preflight/original-entry-refusal.json`. Preserve the exact closed file populations eleven/52, twelve/69 and twelve/168 before and after C027. C027 uses its own absent evidence home and attempt namespace; it does not recover or reopen any C026 entry. Do not rerun C026's already completed refusal preflight or native cells.

Implementation must supply a C027-specific declaration, guarded recorder, independently authored retained reader, sensitivity controls, exact command matrix and accepted source review before any compiler build or tool-version query. Freeze their full physical hashes and review bytes in the new attempt, together with the narrow source diff, original parent commit, fixed-source commit/worktree identity and unchanged files. Independent source acceptance must explicitly name all final hashes, allowed diff, command outcomes, file populations and new object gates. A pending document or successful AST parse is insufficient.

The completed C025 source snapshot and checkpoint remain the frontend prerequisite. C026's consumed language pin stays `63963bbcaf10b6cf01e1df1909239981d4a192a1`; concurrent T001 language candidates are not consumed. Reference data comes from the exact historical C022 artifact bindings declared in C026, with their existing full hashes rechecked before execution. Do not rebuild or rerun the old C022 compiler.

## Three fresh compiler builds

Build a fixed reference first, then independent relocated A and B, using the same frozen fixed compiler source and three independent copies of the already provisioned C025 frontend closure. The old C022 `audioc.exe` cannot emit the proposed flag and is not the new executable reference. A or B cannot double as the reference. All three compiler builds belong to the one C027 campaign.

Use fresh disjoint `reference-fixed`, `tree-a` and `tree b with spaces` roots. Each has its own initially absent/empty Cargo home, Cargo target, compiler tree, frontend tree, inputs and audio outputs. No compiler executable, target cache, new lock, generated module or WAV from another tree or C026 is seeded into these trees. Common installed toolchain/SDK libraries remain explicitly shared prerequisites; this is a source/dependency relocation experiment on the current machine, not fresh-machine provisioning.

The compiler copy allowlist is the original manifest, lock and toolchain files plus exactly nineteen source files:

`artifact.rs`, `compact.rs`, `host.rs`, `invariants.rs`, `lib.rs`, `llvm.rs`, `main.rs`, `module.rs`, `native.rs`, `native_alloc.rs`, `native_public.rs`, `output.rs`, `plan.rs`, `public.rs`, `public_events.rs`, `public_image.rs`, `public_object.rs`, `reference.rs`, `voice.rs` under `src/`.

Each compiler copy must equal the frozen fixed bytes; each file except `src/artifact.rs` and `src/public.rs` must also equal the qualified parent bytes. The complete diff in those two files must be only the specified object-argv insertions. Each independently copied frontend must contain exactly the twenty accepted C025 files:

`Cargo.toml`, `Cargo.lock`, `build.rs`, `.cargo/config.toml`, `rust-toolchain.toml`, `src/accounting.rs`, `src/backend.rs`, `src/bench.rs`, `src/frontend.rs`, `src/host.rs`, `src/ir.rs`, `src/lib.rs`, `src/main.rs`, `src/syntax.rs`, `src/math.aud`, `src/bin/audiorun.rs`, `tools/bench_compare.rs`, `tools/icount.rs`, `tools/json.rs`, `tools/stats.rs`.

Preserve original compiler manifest/lock bytes in every attempt copy. Generate the alternate attempt-only compiler manifest with only the existing Git dependency replaced by `path = "../frontend"`, plus the declared isolated `[workspace]` with `members = ["."]` and `resolver = "2"`. Require no other manifest difference. Generate the new lock offline and inspect its full bytes; never write the alternate manifest or lock into the parent/fixed source checkout.

For each tree, record and require these absolute admitted Cargo requests from that compiler cwd:

1. `generate-lockfile --offline` (120 seconds).
2. `metadata --offline --locked --format-version 1` (120 seconds).
3. `build --release --offline --locked --bin audioc --target x86_64-pc-windows-msvc --jobs 1 -vv` (600 seconds).

Require exact zero status, no timeout/process failure and complete stdout/stderr for each. Metadata must resolve exactly the declared compiler/frontend packages, sole path dependency, no feature/registry/Git graph, compiler lib/bin and the existing six frontend targets including its build script. Check sources and independent caches before/after each build and after CLI processing: nine closed compiler/frontend checks across the three trees. Freeze each actual newly built executable hash before use; do not require Rust executables to have equal hashes when absolute build paths are embedded.

## Actual tools and effective configuration

Use the same actual admitted Python/Git, Rust/Cargo 1.90.0 for `x86_64-pc-windows-msvc`, audio Clang/LLD/LLVM utilities 22.1.8, MSVC toolset directory `14.44.35207` and Windows SDK `10.0.26100.0`. Rust's internal LLVM 20.1.8 remains a distinct reported fact. Bind the actual absolute executables and full selected `.lib`/`.rlib`/`.dll` directory populations with before/after SHA-256; fixed names or version text alone do not prove identity. Tool hashes must match the accepted C026 installed prerequisites unless a separately reviewed tool change is proposed before execution.

Apply the same controlled PATH to all three trees: admitted Rust bin, audio LLVM bin, MSVC linker parent, admitted Git parent, Windows System32 and Windows. Apply the declared MSVC/SDK LIB directories. Inventory and reject unknown Cargo/Rust flags, encoded flags, wrappers, profiles, runners, source replacements and target settings. Require absence of undeclared cwd/ancestor/Cargo-home configuration; retain the known frontend-local configuration and show its effective build-script role. Record effective environment/configuration per command, not merely the shell that launched the campaign. No hidden fixed clock, `SOURCE_DATE_EPOCH`, post-build patch or tool substitution is permitted.

Keep the observed MSVC help exception narrow: only the fixed absolute `link.exe /?` query at the declared version-link slot, reference cwd/environment, 30-second bound, exit 1100, empty stderr, complete stdout SHA-256 `c24aa2b4e62ff6e17631411a2d58e6af13306c4cf6fa0682107205188e7f6afd`, and exact `14.44.35228.0` CRLF banner. This binary version differs from the toolset directory. All producing/version/sysroot/read-only requests otherwise require zero, with only the six declared Native policy refusals requiring one.

## Unchanged actual CLI matrix

Execute the same seventeen positive cells for each newly built fixed-reference/A/B CLI, in frozen order. Paths below denote frozen source inputs copied independently into each tree.

| Fixture and explicit processor | Source | Cells per CLI |
| --- | --- | --- |
| Gain | `examples/gain.aud` | Native O3; LLVM O0; LLVM O3, legacy literals |
| Memory | `examples/recurrence.aud` | Native O3; LLVM O0; LLVM O3, legacy literals |
| IntegerPulse | `examples/integer_pulse.aud` | Native O3; LLVM O0; LLVM O3, legacy literals |
| MathVoice | `examples/math_voice.aud` | Native O3; LLVM O0; LLVM O3, legacy literals |
| RelocatedSteps | `docs/development/C026/literal-steps.aud` | Native O3; LLVM O0; LLVM O3, legacy literals |
| Poly | `docs/development/C013/poly.aud` | LLVM O0; LLVM O3, interned literals |

Each positive argv retains `render INPUT --out OUTPUT --processor PROCESSOR --abi internal --backend BACKEND --llvm-opt OPT --kernel block --seconds 0.01 --llvm-literals MODE --llvm-interval-divisions legacy`. Freeze the actual emitted argument arrays from the existing source; require the resulting 48,000-Hz/480-frame format instead of silently introducing a new sample-rate argument. Poly uses processor `Poly`, LLVM and interned literals only. Each successful CLI must actually build, load/query and process its owned DLL, report no fallback, and retain all generated outputs/streams.

Perform `check` and `inspect` for all six fixtures on each CLI (36 read-only requests). Preserve two Native policy refusals per CLI for `--llvm-literals interned` and `--llvm-interval-divisions first-frame`, using absent input/output and the frozen exact exit-one diagnostic, with no output created (six negative requests). No NativeAllocated, first-frame experiment, active Poly, listening or DAW cell is added. The separate public CooperationEffect qualification below covers the second source change without changing these seventeen internal cells.

The standalone scripts/record_c027.py declares twelve preflight commands (predecessor, existing 24 controls, eight versions, sysroot, twenty separate determinism controls), then three trees each running three Cargo requests, twelve check/inspect requests, seventeen internal renders, four public builds, four public witness processes and two refusals. This is **138 main commands** with exact ordered names in declaration.json. Four separate checkpoint queries bind primary HEAD, C025 delivery, C025 ancestry and fixed-source HEAD; the link-help main slot stays 5. Planned outputs are three fresh compiler builds, 51 internal modules/renders and twelve public modules, with 24,480 internal frames and 384 public frames. Both control suites have complete names and no skips. None has run; exact source acceptance is still required.

## Public LLVM CooperationEffect build/load qualification

Source-only refinement before acceptance: no accepted historical public Gain artifact set exists. Use the source-matched CooperationEffect baseline instead; do not invent a Gain baseline or rerun the old compiler. Each fixed-reference/A/B CLI builds CooperationEffect ordinary exports O0/O3 and direct-event exports O0/O3: twelve public modules total. Freeze examples/cooperation_effect.aud SHA-256 `a95c284968d50b55f907db2effdda24e6bdcc9e798a4e7465e4e6a54b5bb1e93`, processor CooperationEffect, public ABI, LLVM, legacy storage/literals/interval divisions and recomputed pointers off. Vary only optimization and public-events off/on with separate outputs. The seventeen internal cells remain unchanged.

Public build performs object/image admissions; public render is unsupported. The separate frozen scripts/c027_public_witness.py loads one admitted actual CLI DLL per invocation, queries its six/eight exports and processes the existing public module/event tests' integer-dyadic fixture. Twelve witness processes have twelve load/free pairs, no additional build, 33 export calls per ordinary DLL or eighteen per event DLL (306 total). Each processes sixteen samples twice, disjoint partition [16] and in-place [0,3,0,5,0,8,0], for 32 frames per DLL and 384 total. Ordered events at 4,4,9,15,15, state/gain words, requirements, zero-frame calls, prepare/reset/reprepare/release and state/audio canaries are checked. No MXCSR, allocator, timing, general ABI, DAW or listening claim is made. The recorder uses archived frozen witness/oracle inputs and reconstructs the complete numerical receipt, every call/argument/status/state/canary, callback indices/output prefixes and lifecycle words before advancing. The reader reconstructs separately. Draft witness SHA-256 is `c4e3515bcb846e2c420e6c17b46a55bcf55985309c3a892f221f39bfb5af3655`; public-oracle.json SHA-256 is `0b76cef5c89f87dfb55b513ba81e223668ba57982ae171f87a9c66d4c23a1fef`. These are pending source identities, not execution evidence.

Public whole-artifact equality covers .plan/.program.txt/.descriptor.bin/.obj/.dll/emitted .ll: four variants times six files times three tree pairs gives 72 comparisons. All new objects have zero timestamps and complete raw reference/A/B equality. public-baselines.json draft SHA-256 `88a019c4e803390cf2dc3e4f1cf4568f041903399f5dafed8c805ed83e104635` binds 24 accepted C016 files at regression/public-modules/effect/llvm-O{0,3} and regression/public-events/effect/llvm-O{0,3}, confirmed against its artifact_hashes ledger. Twenty historical public Plan/program/descriptor/DLL/IR equalities and four old-object timestamp witnesses remain mandatory, with the source basis and C016/C023 anchors fixed before producing. No post-result historical baseline is allowed.

Public PE/image checks follow its existing six exports `aud_query`, `aud_prepare`, `aud_reset`, `aud_release`, `aud_set_param`, `aud_process`; event cells add `aud_query_events` and `aud_process_events`. Require the actual existing public image/unwind/stack/import/helper-call admissions, exact six/eight export set, valid section-backed RVAs, zero timestamps, no entry point, NX/ASLR and no imports/delay imports. The separate public descriptor sidecar must remain exact; do not impose the internal DLL's embedded descriptor/query layout on the public ABI. Archive all object diagnostics, unwind facts, load/query receipts and numerical witness streams. Direct-event qualification retains current event and in-place contracts; it is not an active Poly or general event-performance claim.

## Waveform and numerical gates

Retain the C026 literal fixture hash `7cc44cd6597b3d9b079cba73d2bbd1d31534f3a7605c2a33a63cc8fa4ef1df61` and independent oracle hash `8e3c6ce2688a84f654a9062a14f7531d9dcc7ecf80b82f9a395d49a185fec528`. The expected sample words do not come from the compiler evaluator.

IntegerPulse frame `n` has word `3e800000` when `(n // 32)` is even and `be800000` otherwise, including positive precommit state at frame zero. RelocatedSteps repeats `bf000000 bec00000 be800000 be000000 3e000000 3e800000 3ec00000 3f000000` sixty times. Compare every raw word. Require finite nonzero MathVoice output and exact cross-backend/cross-tree waveform equality. Gain and Memory receive zero input; inactive Poly receives no events. Their positive-zero output is only a declared relocation/silence gate and does not establish useful gain, feedback or polyphonic behavior.

Each WAV must have the frozen 44-byte header, format 3, mono, 48,000-Hz rate, byte rate 192,000, block alignment 4, 32 bits, 1,920 data bytes and 1,964 complete bytes. Keep exact within-fixture variant waveform population (48 comparisons), independent Pulse/Steps words, and complete reference/A/B WAV equality.

## Artifact equality and the deliberately new timestamp gate

The 372 internal reference/A/B whole-artifact comparisons remain unchanged: three tree pairs, 124 artifacts per pair. Compare complete raw `source.aud`, Plan, `descriptor.bin`, object, DLL and WAV for every internal cell; add Native `.bin`/`.s` or emitted LLVM `.ll` as applicable. The public CLI matrix adds the 72 comparisons declared above, giving 444 comparison records before any separately declared harness outputs. No timestamp bytes are skipped in these comparisons. Every newly generated internal/public LLVM object must have timestamp zero and be completely identical to its fixed-reference object across A/B, including the header. Actual reference internal/public and numerical witness results are admitted before any A work; actual A results before any B work; each cell's gates complete before advancing.

Retain the exact fourteen historical fixture/variant cells and all 74 historical C022 artifact bindings from C026. For C027, **64 retain complete raw equality**: historical Plan, descriptor, DLL and emitted LLVM IR, plus the complete Native Plan/descriptor/object/DLL/bin/s artifact sets. The **ten historical LLVM objects** are intentionally different timestamp witnesses under a separately declared new gate. Their complete raw bytes and original SHA-256 remain untouched and retained. This is not a changed C026 result.

For each of those ten historical LLVM object pairs, require ordinary x64 COFF with matching full extent, new timestamp exactly zero, and complete byte equality outside offsets 4 through 7. Record all actual changed offsets and old/new bytes, both whole-file SHA-256 values and both actual timestamps. If the historical timestamp is nonzero, require actual whole-object inequality attributable only to that field. Parse and compare the remaining header fields, section count/headers/raw sections, relocation entries, symbol and auxiliary tables, string table and section code/data directly with bounds and overflow checks. Any format/bigobj change, extent change, changed byte outside the four-byte field, malformed structure, added/dropped relocation or changed code/data rejects the cell. Do not write a normalized file or report an edited-file hash as full original equality.

RelocatedSteps has no historical C022 artifact baseline; its three fixed-reference cells instead require the independent words and complete new reference/A/B artifact equality. Every new LLVM object, including these and interned Poly, must satisfy ordinary x64 COFF/zero timestamp. Keep actual internal DLL gates: PE64/x64, PE/export timestamps zero, no entry point, NX/ASLR mask, exactly the three owned exports at valid section-backed RVAs, no imports or delay imports, and exact descriptor bytes occurring once. Public artifacts use their separately declared ABI gates above. Keep source-generated-call/import checks and actual host query/load/process success. Emit all facts for the real bytes; neither source inspection nor disassembly labels substitute for raw checks.

Keep path-bearing metadata, command/build receipts, optimized LLVM IR, tool diagnostics, headers/disassembly, import libraries and Cargo outputs outside the predeclared whole-artifact equality set, as in C026. Retain their complete hashes/bytes and required provenance/facts. The proposed flag is absent from both optimized-IR argv arrays; source review checks that separation. No new exclusion may be invented after an observed difference.

## Sensitivity, retention and interpretation

Add source-reviewed retained-data controls that demonstrate rejection of a nonzero new-object timestamp, a changed byte outside offsets 4..7, a changed section/relocation/code byte, changed Plan/descriptor/DLL, and a wrong Pulse/Steps sample. They must exercise the actual independent reader/admission boundaries with immutable fixtures or disjoint temporary copies, including malformed/out-of-range structures. A control must not mutate any historical or campaign output. Preserve the existing closure/config/entry/metadata/refusal controls. Source-authorized tests and a passing control count do not themselves establish the installed LLVM hypothesis.

Record the complete source archive, declaration, accepted review snapshot, actual tools/libs/config, command manifest and each command's exact argv/cwd/environment/timeout/start/end/status/stdout/stderr. Retain all files and full failure populations. The first timeout, unexpected status, source/tool/config drift, historical gate failure, waveform mismatch or object mismatch closes C027 FAILED, stops later commands and publishes no passing receipt. Do not retry a favorable cell, change a baseline, mask a difference, silently widen a timestamp allowlist or infer success from an earlier partial phase.

A result may pass only after the recorder completes the full fixed internal/public matrix, source/tool/closed-predecessor populations remain exact, and the independent retained reader verifies the final accepted three-build/51-internal-render/twelve-public-build declaration, separately frozen numerical witness, complete expanded command manifest and every equality/numeric/object gate from archived bytes. An additional independent review must bind the resulting receipt, source archive and command/history closure. Report any failure truthfully; passing this scoped protocol would establish current-machine artifact determinism and relocation for the declared internal fixtures and public CooperationEffect variants, not fresh-machine installation, comprehensive DSP correctness, full prior regression, timing, DAW loading or listening. All concrete recorder/declaration/reader/control/witness/oracle/baseline/protocol hashes and independent source acceptance are still required; no producing is approved by this draft.


## Source freeze and promotion boundary

The primary qualified nineteen Rust files and original manifests remain unchanged throughout the campaign. Fixed source is isolated at `C:/Users/profe/.codex/worktrees/c027-deterministic-coff/MusicalQCompiler`, commit `500860040cb5b024bf8b398c2f60394eb16703b5`, parent `5d7edb733910afb9040ef1147220a3e3b8150ec8`. Keep primary `source_hashes` and isolated `fixed_source_hashes` separate, including distinct source archives. Only the two exact inserted option tokens may differ. A pass qualifies that isolated fixed source; it does not promote it into primary or relax inherited C023/C025 source checks. Any promotion is a later explicit reviewed action.

Before checkpoint/tool queries, the recorder requires its compiled mandatory source-name population, every physical full hash and declaration full hash in the accepted review bytes, the exact three failed C026 closures and the declared fixed-source hashes. Self-binding JSON/review cycles are excluded; the physical declaration and captured review are separately snapshotted. It rechecks that captured review before archival and at final closure. Actual retained Clang command arrays are admitted per cell: the deterministic option occurs immediately before object -c and is absent from the optimized-IR request; public fomit-frame-pointer stays unchanged. Rust Windows verbatim path spelling in diagnostic argument logs is interpreted as the same declared absolute path; complete raw diagnostic bytes remain untouched outside the machine-equality set.
