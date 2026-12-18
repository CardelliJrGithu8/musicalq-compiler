# C032 actual recovery data and primary source intake review

2026-10-12. Independent reviewer: `c030_promotion_review`. **C032_ACTUAL_DATA_AND_PRIMARY_SOURCE_PROMOTION_ACCEPTED** for the exact recovery result and bounded prospective intake below. This accepts the actual qualification data and permits root to run the reviewed primary intake helper. Primary source promotion has not occurred at this review point; its separate receipt and documentary commit remain required.

## Bound identities

| Anchor | Identity |
| --- | --- |
| Successful recovery workspace | `C:/Users/profe/.codex/worktrees/c32r1/MusicalQCompiler` |
| Actual producer source commit | `baff9e309472106e32ee5f8c8dbef5792c55a6a1` |
| Reviewed recovery source/declaration freeze | `c51e12cb40f15aade2922849848d0e9a1416a9b8` |
| Primary base | `dd45931a72ba02d9b1a240447fb96be3a78bc35d` |
| Successful `evidence-recovery01/validation.json` SHA-256 | `63b55af473a1bd67ea7f3a72615a63164683d1ba6fbd2688f7172431a94df4ee` |
| `DECLARATION_RECOVERY_01.json` SHA-256 | `92798473b7cdc19a14e0e51b0b750c6a4a631b787ede9c1f5a2564cae44a3de9` |
| `SOURCE_REVIEW_RECOVERY_01.md` SHA-256 | `6d4e43964ec50870a54a9def265de1e8e17ddd8932689db1e3925a46c2bf5f94` |
| Recorder SHA-256 | `1b5985c62ecd5c02d8a6add63726cc7412de7c8430ab355737d8102191ebdf40` |
| Root `root-run-02.json` SHA-256 | `0ac79361b27fe039be6192220d96523f76a29e638e73162fe86dd9a663f56c75` |
| Root stdout SHA-256 | `26b552072c5bfae244d7311c2526fe9f46cedb7b7fddda500131e03bef5d7e7d` |
| Root stderr SHA-256 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `ROOT_DATA_CHECK_01.json` SHA-256 | `dc4b498a4d525e6cc2ae97a4df33d22686c618c9d61b8ff45ac0d1dc768b637c` |
| Reviewed primary `artifacts/development-C032/promote_recovery01.py` SHA-256 | `dd84a036736c4e1dc63635ccb35902df0b57cd3ce6e34fa294662b5a20bfce36` |

The reviewer read retained JSON, raw command/test/build/metadata streams and the bounded WAV/object controls. Individual hashes bind this receipt, root custody/streams, Entry state, root data check and prospective helper. No producer or project reader was imported or executed; no compiler, build, suite, tool-version command, Native load, audio render or promotion was executed by this reviewer. Full current source/artifact/executable hash custody is root's separately recorded recheck, not an independent bulk hash claim from this reviewer.

## Actual completion and target inventory

Root session `55881` closed exit **0** after **424.7215792000061 seconds**. Its stdout lists every command index 00 through 48 once, each exit 0, followed by `C032_RECOVERY01_COMPOSED_SOURCE_QUALIFICATION_PASS`, 154 tests and 49 commands. Root stderr is empty. The custody source commit, recorder/declaration/review identities and stream hashes bind the actual recovery; the outer launch's inherited Cargo variables are distinct from the isolated per-command environment recorded by the producer.

The 49 records contain two source checkpoints, four tool-version queries, the local Git fetch, offline metadata, two cache checkpoints, one all-targets compilation, 25 suite invocations and 13 additional CLI calls. The compilation argv is Release, offline, locked, Windows x64, `--all-targets --no-run --message-format=json -j1`. The raw build JSON ends with successful `build-finished` and contains **32 compiler test-profile targets** plus the ordinary `audioc.exe` companion. The receipt binds **33 executable files**. Metadata has exactly the compiler and declared MusicalQLang package, with no replacement path dependency or extra package.

The complete 32-target inventory is lib, audioc, 24 integration targets and all six Rust examples: `allocation_benchmark`, `batch_benchmark`, `block_benchmark`, `inspect_public_object`, `interval_benchmark`, and `tick_compile_inputs`. The declaration and receipt target maps are equal. Those examples and the zero-case audioc harness were compiled, not executed. Compiler-owned populated suites were executed directly once with `--test-threads=1 --nocapture`; frontend-owned tests and doctests were not executed.

The reviewer read all 25 raw suite streams, extracted each `test ... ... ok` name, and compared exact sorted names both to the declaration and the receipt. All **154 declared names** match, with one successful summary per stream and zero failed, ignored, measured or filtered counters. Counts are lib 14, allocation 8, artifact_reuse 2, compact_encoding 1, conformance 13, frontend_compatibility 8, host_cooperation 8, invariants 4, llvm_interval_divisions 5, llvm_literals 4, llvm_tick_policy 3, module_boundary 4, native_public_encoding 1, native_tables 7, public_compact 5, public_event_encoding 1, public_events 6, public_llvm_literals 4, public_llvm_ssa 5, public_modules 8, public_object_diagnostics 7, public_pointer_lifetimes 3, table_read 16, typed_scalar 9 and typed_state 8. No aggregate count substitutes for exact names.

## Numerical and artifact controls

The five internal CLI render streams report the selected Native or LLVM backend with no fallback and 96 executed Windows x64 frames each. The reviewer read each complete 428-byte WAV and compared it to an independently assembled literal header/payload: IEEE float mono, 48 kHz, 96 frames, with raw words `3e800000` for frames 0–31, `be800000` for 32–63, and `3e800000` for 64–95. All five complete files match this nonzero pulse oracle, totaling **480 checked frames**. Their common retained SHA-256 is `6c967bc5cb7ab2070bb7252b321c85ddeca10bb805c619487e42d68a356b393e`. This covers Native O3 once and LLVM O0/O3 twice each.

The reviewer also read all 12 files of the **six LLVM object pairs**, compared complete bytes within each pair, checked x64 COFF machine `8664`, checked raw timestamp bytes 4–7 equal zero, and checked the recorded lengths. Pair lengths are internal O0 1758, internal O3 1582, public ordinary O0 3066, public events O0 5103, public ordinary O3 2485 and public events O3 3666 bytes. The eight public CLI streams report the ordinary six-export or events eight-export public aud v1 form with no fallback. These are bounded repeated-object controls, not a universal reproducible-build assertion.

The **24 stable Native table output identities** exactly equal the predeclared C029 map, eight outputs each for dynamic, folded and maximum resources. Root's live retained-byte recheck confirms their actual bytes. The seven native_tables cases include literal words and signed boundaries, default-path refusal, malformed object/image/identity rejection before execution, read-only/nonexecuting shared resources with independent instances, host events/partition/in-place/lifecycle behavior, and zero Rust heap operations in processing. C032 inherits the internal nonallocated table foundation; ordinary/default/public/allocated/LLVM table-bearing emission remains refused. This does not introduce a new public table API.

## Admission, retained custody and failed attempt

All 49 records have contiguous unique indices and zero exit codes. Their isolated Cargo home/target, one build job, disabled incremental state and offline setting match the declared environment; only the local fetch sets offline false. Every suite has its own matching `artifacts/1/t/00..24` and `artifacts/1/temp/00..24` roots. Raw source status contains exactly the owned recovery reservation; raw cache HEAD is `019c8cebea9223aa38a3f5fe94eb26be1ba716ff`, and raw cache status contains only `?? .cargo-ok`. The recorded versions are Rust/Cargo 1.90.0 and LLVM/LLD 22.1.8, without a new reviewer version query.

The report's **107 compiler-input**, **113 source**, **608 SDK/library** and **10 tool** maps match the frozen declaration. Its finite configuration inventories retain the exact two source and one cache 102-byte exceptions, with no admitted root/ancestor/Cargo-home config. Source, canonical-path/reparse, cache/pin, SDK, tool, predecessor identity and Entry gates are the accepted producer's per-boundary checks. Suite suffix bounds remain equal to the declaration, with the prior reviewed 249-character maximum under 259. The report records **357,444,930 artifact bytes**, below the 2 GiB cap. `ROOT_DATA_CHECK_01.json` records exact live equality for **7,994 artifact files**, all 113 source bindings, all 49 raw command streams and all 33 executable bindings.

Entry is **PUBLISHED**, bound to the exact successful receipt. The individually read reservation SHA-256 is `4202d46d238dd999aacbbc8071b81b1b90f2f00356b765a8833679b7066262b0`; terminal outcome SHA-256 is `f68ac18cdce98bc9642ea41ed0fc94e408fcc2803eda7bc957618625cc7b7d5f`. The receipt still says `primary_promotion: false`.

The first genuine producing attempt remains a failure at original metadata `0c502b1fbda0e09c7b90d9b5aac22f97390761f5`, sealed `d9d90f85062695392e36ad3b7fed7d2ba5a04085`, with audit hash `f7a7f67baa721c3e5137a7298796a883dd43229793c98a0ce432b9a72c4eaddb`. It completed two zero-exit Git queries and no tool/fetch/build/test/Native work, then rejected its own untracked Entry directory. The successful recovery carries that unchanged audit and the accepted **126 predecessor identities**, checks them at every command boundary/completion, and reports **two actual producing attempts, zero unchanged reruns**. The original source review remains historical and unchanged; its missed reservation/status interaction is not rewritten as successful qualification. Unexecuted prelaunch corrections are not counted as producing attempts.

## Accepted primary intake scope

The acceptance applies to the exact helper hash above, which remains unexecuted at this review point. It binds this receipt/source head, declaration, source review, actual data review, root custody/streams and PUBLISHED Entry; requires primary HEAD at the declared base and an empty staged index; checks every source/destination/metadata/delivery conflict before mutation; rejects dangling links, aliases, junctions/reparse points and nondirectory parents; and creates physical before-byte backups before source writes. Its final corrected parent traversal uses `os.path.lexists`, with `plain(parent).is_dir()` required.

Root may copy only the **38 declared tracked source/fixture paths**, then require exact equality of all 107 compiler inputs and extra fixtures, copy the owned recovery declaration/review/receipt/Entry records, and deliver the exact qualified CLI to the fresh primary `artifacts/development-C032/compiler` directory. Unowned source, prior documentary evidence, failed attempts, historical artifacts and physical sibling handoff entries must remain untouched. The helper records physical rollback identities and a separate primary intake receipt; root retains ownership of execution, post-intake checks and documentary commit.

The composition is qualified C030 `7a8cb7257239b1fc1f8d2b70f9c2597ce5b41642` plus exactly two separately qualified C027 `-mno-incremental-linker-compatible` object-only token insertions from `500860040cb5b024bf8b398c2f60394eb16703b5`. C027 is explicitly added, not inherited from C030. The original inverse-token equality and the frontend Git pin are unchanged. No whole-tree merge, V001 API/pin adoption, C031 code, sibling source integration, performance claim, broad repeatability claim, listening/DAW qualification, plug-in release or installation is accepted here.

No unresolved substantive actual-data or bounded promotion-helper finding remains. `DATA_ACCEPTANCE_01.json` binds this decision to these observed identities; it must not be used for another composition, receipt or helper.
