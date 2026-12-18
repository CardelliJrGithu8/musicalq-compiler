# C098 actual build and partial test data review

Status: C098_ACTUAL_BUILD_AND_PARTIAL_TEST_DATA_ACCEPTED

The retained build passes. The retained test phase fails. This review accepts the build inventory/process evidence and the individually completed test evidence for explicit later reuse; it does not turn the failed phase or failed allocation method into a pass. The original failure and unrun checks remain required evidence.

The reviewer authored the processing core and delegated helper-CFG repair, including its private helper test. This is an independent review of the Root/Link runner's actual artifact, process, preservation and admission records, and a structural review of completed harness/JSON evidence. It is not independent semantic certification of that core or helper test. Root separately reviews literal report values and the source semantics. The review used only ordinary file reads, streaming SHA-256, JSON/AST parsing and source comparison. No project module, producer, guard, compiler, test, model or generated DSP was executed or replayed by the reviewer.

## Bound records

Paths below are relative to the repository root `C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler`.

| Record | Bytes | SHA-256 |
| --- | ---: | --- |
| `docs/development/C098/SOURCE_FREEZE_01.json` | 476,508 | `8920ba5dc16f4f8a49d5a174d1db7e9377738f068b4779761c7c3d73baac7f7c` |
| `artifacts/development-C098/INPUTS_01.json` | 262,830 | `1cc3d928c753525cabf734b73b939069b64e1b0710c12e89141e98a41de6f3e8` |
| `docs/development/C098/SOURCE_REVIEW_01.md` | 3,595 | `7b8ad906b218f725cb60761e812d717a31e4b44f2028131e0d08313b3961d679` |
| `scripts/c098_validate.py` | 36,195 | `76b3283b64d4dcf1e196d1c7d7d2a51d02a05c8b89f8b716dea6bd233840dbff` |
| `scripts/c097_bounded_command.py` | 5,548 | `5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9` |
| `artifacts/checkpoint-C098-01/build/RECEIPT_01.json` | 85,331 | `d2819eb68d508e9136984cbbe85e7fb6f2e55a958c41d034b2416bb91d57563c` |
| `artifacts/checkpoint-C098-01/build/CARGO_TARGETS_01.json` | 83,973 | `b025a2571a5bc76ea8dc27b77186880791a738b5fa80a47311a79ddfc1154692` |
| `artifacts/checkpoint-C098-01/build/cargo.invocation.json` | 60,894 | `f0cdc79d26ca93f55845490d24c3db7b5a0dd305d01298fe986a0934536328ec` |
| `artifacts/checkpoint-C098-01/build/cargo.result.json` | 55,920 | `c923f96b61e5a03e7aebcfe13e5abc8d02887eb17d3f6af63127e2ecaeb52c7d` |
| `artifacts/checkpoint-C098-01/build/cargo.stdout` | 81,453 | `8600d83f212953997cc9cdf420ab9a9a15db1b0e108502dba15bc7bb881c248c` |
| `artifacts/checkpoint-C098-01/build/cargo.stderr` | 357 | `f29f3d5491370320528a16bbf29854b59f72ef0314d9f4bfe1c44dd636d3d2ef` |
| `artifacts/checkpoint-C098-01/test/integration.invocation.json` | 60,841 | `73236dcbb3688c4a5b94ccf3fbd4d000f3afeb4430094f815b17d8074d2e6608` |
| `artifacts/checkpoint-C098-01/test/integration.result.json` | 55,007 | `4d2ab00e42a3aab7cfa0719f033088af3a1b42a4c9b2de7a53c4c14425035e7a` |
| `artifacts/checkpoint-C098-01/test/integration.stdout` | 75,818 | `9e71cf3cb6acc2bede21c1f50bf4cbbec9feef138341ec1847752c568bbbb8b1` |
| `artifacts/checkpoint-C098-01/test/integration.stderr` | 0 | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |
| `artifacts/checkpoint-C098-01/test/private.invocation.json` | 60,872 | `d26fe053f2ff601d01cf459a8ed6b5bb8a562ee547608b19890a5494f1f50af2` |
| `artifacts/checkpoint-C098-01/test/private.result.json` | 55,013 | `dbace6ad9bfea51a8df078d3344582f972dde68170393e8c222a3a0827371df5` |
| `artifacts/checkpoint-C098-01/test/private.stdout` | 243,654 | `43b002301048e638a07ffc17a94786a81ee5025a8190ab34ac556d2d2c28af8a` |
| `artifacts/checkpoint-C098-01/test/private.stderr` | 316 | `983a9160a247b6e488671aa0e875cac34055ecd23a4b479fe28976baf9c35010` |
| `artifacts/development-C098/BUILD_POSTCHECK_01.json` | 60,401 | `6d92a2255176b62068ad8cb5f952ea822fdb429847e1f938edb6e233c59642a5` |
| `artifacts/development-C098/TEST_POSTCHECK_01.json` | 62,281 | `850c6889481894d7560b0d98146344ac9a8e36361a017a210546848c80ca7632` |
| `artifacts/development-C098/TEST_FAILED_01.json` | 2,248 | `cc82e6a955b7e51fa73dd8ac020b307b09abc49d99ef14429735107669c9ede0` |

The build receipt's `target_inventory`, Cargo stdout/result and selected executable bindings match these physical files. The build postcheck binds the same receipt. The test postcheck's action error equals `TEST_FAILED_01.json`; its receipt is null and the failed record's completed outcome is null. `artifacts/checkpoint-C098-01/test/RECEIPT_01.json` does not exist. The test namespace contains exactly the integration/private invocation, result, stdout and stderr records: eight files, with no CLI captures.

## Build inventory

All 66 raw Cargo JSON messages were independently parsed: 42 `compiler-artifact`, one `build-script-executed`, 22 `compiler-message` warnings and one successful `build-finished`. The 42 artifact rows exactly equal both the retained inventory and receipt. Their signatures preserve all 41 C097 targets and add only `c098_processing` as a test target. All 42 artifact rows record `fresh:false`.

All six actual Rust examples are present: `allocation_benchmark`, `batch_benchmark`, `block_benchmark`, `inspect_public_object`, `interval_benchmark`, and `tick_compile_inputs`. All 22 `dead_code` warning identities and multiplicities equal the retained C097 raw Cargo baseline. No new warning identity was found.

The union of actual Cargo filenames/executables has exactly 84 distinct, casefold-distinct files. All 84 were independently stream-hashed and size-checked: **990,921,888 bytes**, with no mismatch. The canonical compact JSON digest of the sorted artifact map is `6ca66328522e818b2067bb1aa1e9f62079f2a8b702ff17708c296a317ed4a537` (`json.dumps(map, sort_keys=True, separators=(',', ':'))`, UTF-8).

The selected compiler executable is SHA `e739752ff8df8bdc08ee5917de1e5f2af84a7ec3cf0d96bc76bf53456e61089c`; the selected integration harness is `065aadc15b042ced2e678e0be2981cacf5551798324886acae3815cce19a0cf3`; the selected private library harness is `c367991413764f8c7cf28528df539d9c46ab61c996887df8123306c83f0ca33f`. Both test invocation records identify those exact held build artifacts.

Cargo used `test --offline --locked --all-targets --no-run --jobs 1 --message-format=json`. This compiles and links compiler/test/example artifacts; dependency build scripts and compiler tools may execute. It executes no selected test harness or example through that compile command and provides no emitted DSP, host or runtime qualification.

## Three actual bounded commands

| Primary command | PID | Actual / expected exit | Observed seconds | stdout / stderr bytes | Resource polls | Primary-exit active / total Job processes |
| --- | ---: | --- | ---: | ---: | ---: | --- |
| Cargo all-target no-run build | 22880 | 0 / 0 | 47.7921652 | 81,453 / 357 | 43 | 1 / 92 |
| Integration harness | 33040 | 0 / 0 | 1.5105775 | 75,818 / 0 | 1 | 0 / 2 |
| Private library harness | 6588 | 101 / 0 | 2.7981757 | 243,654 / 316 | 2 | 0 / 2 |

All three records show created, assigned to the Job before resume, and resumed. Their stdout/stderr physical lengths equal the result counters; captured and observed combined byte counts agree. Each uses 180 seconds primary, five seconds cleanup and 2,097,152 combined stdio bytes. There is no timeout, overflow, process error, handle-close error or cleanup error. All cleanup results are verified. Cargo had a remaining descendant at primary exit and requested tree termination; the two harnesses had no remaining active Job processes at primary exit. The reported Job totals are 92/2/2, not three total processes. Peak committed Job memory is 498,384,896 / 3,371,008 / 6,905,856 bytes. These durations and memory samples are containment observations, not DSP timing or WCET evidence. Disk and nested-file limits remain polled observations with possible overshoot.

Launch-gate usage ages are 9, 13 and 18 seconds. The two independently hashed contexts are `USAGE_BUILD_01.json` SHA `2183e5d8413b064a2a3be35721502a75e0a5f2017f90dc0324a745499963dda1` and `USAGE_TEST_01.json` SHA `4432c0998a8ba1965e6393389e53a2588e326021ca99e743ab5fe705aaaaed69`. All actual observations allow ordinary work, bind reset/expected-reset 1793293898 and use no remaining-percentage floor. Final usage ages are 74 seconds for build and 27 for test; this review does not create fresh execution eligibility.

## Completed and incomplete test evidence

The integration raw summary is exactly three passed, zero failed/ignored/measured/filtered. All three method names are retained: `actual_program_emission_and_resource_facts_are_preserved`, `request_bounds_are_profile_violations`, and `source_setup_and_existing_frame_admission_are_honest`. Its four canonical processing JSON markers are permitted/admitted with no diagnostics, and three request-rejection records are violation/not admitted. All seven records parse fully as schema `musicalqcompiler.processing`, version 1, static emitted sites, with physical-stack/machine/image/runtime/WCET flags false.

The private raw summary is six passed, one failed, 51 filtered. The six successful methods are:

- `actual_guard_and_progress_anchors_are_required`
- `inspection_limits_block_admission_before_unbounded_work`
- `malformed_unknown_and_cyclic_reachable_code_fails_closed`
- `reached_body_allocators_and_transitive_edges_are_causal`
- `reached_helper_cfg_cycles_are_unknown_and_acyclic_helpers_are_permitted`
- `unresolved_indirect_and_changed_asm_behavior_are_unknown`

The allocation method `actual_allocations_must_match_the_certified_private_shape` fails in the test helper at `src/processing_tests.rs:26`, because its global replacement selector `%context = alloca [12 x i32], align 16` matches **two**, rather than the required one, ordinary/event occurrences. That assertion precedes construction and analysis of the `CONTEXT_COUNT` mutation. It therefore identifies an ambiguous test selector; it does not establish a production allocation-analysis failure.

Exactly 23 distinct negative JSON markers parse fully: `BODY_ALLOCATOR`, `TRANSITIVE_ALLOCATOR`, `DECLARED_BODY`, `INDIRECT_CALL`, `CHANGED_ASM`, `DYNAMIC_ALLOCA`, `EXTRA_FIXED_ALLOCA`, `EVENT_BOUND`, `CURSOR_PROGRESS`, `FRAME_PROGRESS`, `DUPLICATE_BODY`, `MALFORMED_BODY`, `UNKNOWN_OPCODE`, `ATOMIC_LOAD`, `ATOMIC_STORE`, `REACHABLE_CYCLE`, `VIOLATION_DOMINATES_UNKNOWN`, `MODULE_BYTE_LIMIT`, `MODULE_LINE_LIMIT`, `FUNCTION_LIMIT`, `GRAPH_DEPTH_LIMIT`, `SYMBOL_BYTE_LIMIT`, and `HELPER_CFG_CYCLE`. They are exactly the frozen 25-label set minus `CONTEXT_COUNT` and `BLOCK_ALIGNMENT`: three violation and 20 unknown, each not admitted with diagnostics. One separate `C098_ACYCLIC_HELPER` record is permitted/admitted with no diagnostics. These records retain the static scope and false runtime/machine/image/stack/WCET flags.

`DYNAMIC_ALLOCA` and `EXTRA_FIXED_ALLOCA` belong to the failed method, but their status/code assertions and their subsequent `alloca` diagnostic checks completed before the later selector panic, as the frozen source order and actual output show. Their individual completed reports can be retained; the entire allocation method cannot. `CONTEXT_COUNT` and `BLOCK_ALIGNMENT` have no marker and receive no result credit. All 13 planned CLI invocations and the test phase's combined receipt remain unrun/absent. The failed phase is not silently retried.

The old active unit source is 9,875 bytes, SHA `e3e20b4e1963f30db918b2e858f9ad90da824c416e9fd2a0c2efd2441376e088`. The integration source is SHA `6a1d41630e2cc718d0fc1226cfab9dbf9b12c1cb0e57eba8e3a65044bb53b3bb`. Future reuse must bind those original source identities, held executable hashes, raw streams, this partial-review limit, and the source-preserved successor epoch. This review authorizes no recovery execution or new admission waiver.

## Preservation, resources and final gates

Both build and failed-test postchecks preserve full-history source checks before and after, all 1,062 physical pins, 1,034 historical logical sources through the same three exact before-source aliases, nine tools, 23 configuration-presence bindings and namespaces 14/16/31/62. The C097 closed-parent check records 139 files and 4,410,468 bytes. This review independently rehashed all 1,062 current physical freeze paths (448,579,204 bytes) and checked all four namespace memberships again, with no mismatch. It did not replay historical campaigns or invoke old guards against changed sources.

Both postchecks have `errors:[]`; the test action error is still non-null and retained. Resource samples report no pool errors, with these actual post-phase values:

| Sample | free C / required C bytes | free D bytes | Available physical RAM bytes | C098 output bytes / cap | C098 build bytes / cap | Temporary bytes / cap |
| --- | --- | ---: | ---: | --- | --- | --- |
| Build | 135,362,211,840 / 102,347,937,725 | 959,251,959,808 | 41,035,685,888 | 1,666,135 / 67,108,864 | 1,020,970,139 / 2,147,483,648 | 0 / 67,108,864 |
| Failed test | 135,042,981,888 / 102,347,937,725 | 959,249,428,480 | 41,574,129,664 | 2,487,700 / 67,108,864 | 1,020,970,139 / 2,147,483,648 | 0 / 67,108,864 |

The D minimum is 4,294,967,296 bytes; RAM minimum 8,589,934,592. Recorded Git growth is 31,979,005 against 33,554,432 bytes in both post samples. Existing inherited pools and holds are retained; this review changes no cap, free-space minimum or usage rule.

## Narrow checkpoint utility source correction

`artifacts/development-C098/checkpoint_metadata_01.py`, 3,341 bytes, SHA `d89c74c8ac4af2cc35c3eb163c132058b362e8fe6eb64b91ea721602052e5c49`, is source-accepted for its narrow metadata role in the unchanged C098 epoch. The exact predecessor remains at `artifacts/development-C098/source-review-before/checkpoint_metadata_01.py`, 2,989 bytes, SHA `952471e8b1653f51fa2a0b0cc160da104270ce0e82493247faac84115f4bd9a7`.

The source delta replaces trust in an unauthenticated freeze-provided runner hash with literal runner `76b328...40dbff`, freeze `8920ba...ac7f7c`, and accepted review `7b8ad9...1d679` hashes, checking the supplied review hash and physical review before `exec_module`. The rest of its exclusive pre/post journal, independent checks, protected handoff/config hashing and zero compiler/test/model/DSP execution role is unchanged. AST parsing and the exact delta were reviewed; the utility was not executed here. It is outside the build closure and cannot be used as an implicit guard against later active-source changes.

No unresolved inventory/process/preservation finding was identified. The failed allocation-selector defect and the unrun two controls/13 CLI checks remain explicit pending work; build success and partial retention do not constitute C098 test-phase success or runtime permission.
