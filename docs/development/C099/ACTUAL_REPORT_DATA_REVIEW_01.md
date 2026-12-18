# C099 actual report and CLI data review

Status: C099_ACTUAL_REPORT_DATA_ACCEPTED

No actionable report-data finding was identified. The completed selective recovery has one passed corrected method, four allocation reports and all 13 declared CLI results. C098 remains build-passed/test-failed; its failed method and raw failure are retained, not relabeled as a passing old harness.

The reviewer authored the processing core and C099 runner/metadata producers. Root authored the selector correction, which this reviewer independently source-reviewed. This actual-data review independently parses retained bytes and literal report/compatibility joins; it does not self-certify the core or runner, or replace Root's independent process/source/resource/usage review. Only stdlib file reads, SHA-256 and JSON/byte comparisons were used. No project definitions, compiler, tests, CLI, model, host or generated DSP were invoked or replayed.

## Exact bindings

Paths are relative to `C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler`.

| Record | SHA-256 |
| --- | --- |
| `docs/development/C099/SOURCE_FREEZE_01.json` | `74d827101fc6efd9dfe6ec9d25b9615aede65176bb2f2e9fbaa658cd47c66c17` |
| `artifacts/development-C099/INPUTS_01.json` | `e73e04ba913c44f96227ae9f00645f0726ea0786c469d488a6ed5d16aa018f38` |
| `docs/development/C099/SOURCE_REVIEW_01.md` | `884aeb2102bce7cfcdd662e855a6fcd85a566ac14d465ed46122f2e0cb2d8d34` |
| `scripts/c099_validate.py` | `c8cd72d3f9a0896abf3a3cc32af035ffbbb2e043105fe4cb4bdf9b83145e8b6a` |
| `src/processing_tests.rs` | `fe10f1515db05f415754afea92111a15e2cfcca066b40ea6fa320df0fa7947ea` |
| `docs/development/C099/SELECTOR_SOURCE_REVIEW_01.md` | `2ecbf566a79e33c0dd272cfa77e9c76d49139d844fc175653b1d70e6bcf6708d` |
| `artifacts/checkpoint-C099-01/build/RECEIPT_01.json` | `0868b2c6ae559e20a6daf78fdeec209d8071a0ea4b8d86c503513efaa86629f6` |
| `artifacts/development-C099/BUILD_POSTCHECK_01.json` | `af2b109e363e4ddaf6b963befa7aaeedf673756769db8b4f33ead7bda5756878` |
| `artifacts/checkpoint-C099-01/test/RECEIPT_01.json` | `76c1745e775438cff9c85d8473be27381ba7ce5953debf07fea31c95455a9ad4` |
| `artifacts/development-C099/TEST_POSTCHECK_01.json` | `19231c3fb8e7918ab3330b8810aa796c8f9d0f42d4513b8970b2ad2418806ff3` |
| `artifacts/checkpoint-C099-01/test/allocation.stdout` | `caca5307b37910eb50a9ebc0dddbea7a386d107a6b307a01fe9f82f896676d09` |
| `artifacts/checkpoint-C099-01/test/allocation.stderr` | `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855` |

The build receipt identifies held new test executable SHA `50fb617022e3dd534f10b59b8696ef805bbc62013e7cd2b876a273de7afd3654`, the admitted frontend rlib `ce560e4885e66b84512739c0b0bb5a588cb931ee37b26c7b0e108b437003353d`, and a reconstructed direct-rustc command. It is not an observed replay of Cargo's internal command or a second all-target build. The test receipt binds that build receipt and clean build postcheck, current INPUTS/freeze/runner and unchanged qualified helper.

## Corrected allocation method

The raw summary is exactly one passed, zero failed/ignored/measured and 57 filtered, with empty stderr. The selected method is `processing::tests::actual_allocations_must_match_the_certified_private_shape`. Its four distinct JSON markers equal the receipt's fresh marker map and all report Unknown/not admitted, MQC-P0002, processing phase, null primary source span and no related source spans.

| Control | Actual fixed IR allocation bytes | Actual cause/data |
| --- | ---: | --- |
| DYNAMIC_ALLOCA | 72; accounting incomplete | Existing dynamic body alloca; dynamic/unsupported extent and noncertified allocation causes. Full JSON exactly equals its C098 completed partial report. |
| EXTRA_FIXED_ALLOCA | 1,048,648; accounting incomplete | Existing extra `[1048576 x i8]` body allocation; shape and fixed-count/byte causes. Full JSON exactly equals its C098 completed partial report. |
| CONTEXT_COUNT | 76; accounting incomplete | `aud_process_events` context is `[13 x i32]`, with certified layout still48 bytes. Actual shape, fixed-count/bytes and missing12-word anchor causes. |
| BLOCK_ALIGNMENT | 72; accounting incomplete | `aud_process_events` block remains `[24 x i8]` but align4; actual shape/alignment and missing align8 anchor causes. |

The two newly reached reports identify the intended event function and changed operand through emitted-line effect details and diagnostics. They do not receive credit from an unrelated frontend failure or the previous ambiguous selector. The corrected method's first two reports are repeated observations, not two new distinct controls.

## Actual CLI streams

All 13 invocation/result and stdout/stderr bindings were compared with the receipt and physical files. Actual exit codes equal the predeclared expected0/1 values. Every returned processing JSON parses completely; no human line is mixed into those streams.

| CLI case | Exit | stdout / stderr bytes |
| --- | ---: | ---: |
| dependencies-legacy | 0 | 1,413 /0 |
| dependencies-default | 0 | 1,413 /0 |
| dependencies-explicit | 0 | 1,413 /0 |
| processing-incoming | 0 | 10,118 /0 |
| processing-computed | 0 | 10,118 /0 |
| processing-latched | 0 | 11,069 /0 |
| processing-dyadic | 0 | 13,698 /0 |
| frames-over | 1 | 0 /10,479 |
| events-over | 1 | 0 /10,479 |
| zero-frames-events | 1 | 0 /10,476 |
| analysis-command | 1 | 0 /75 |
| request-analysis | 1 | 0 /77 |
| setup-none | 1 | 0 /66 |

Legacy/default/explicit dependency stdout is byte-identical, SHA `f5bde521e0509e5341e8d0b95791bff9c0f434ac8cc98cb757e94b1d86e42497`, with empty stderr. Actual invocation paths identify the held C097 legacy CLI and C098 normal CLI; their physical executable hashes match the invocation bindings.

All four processing positives equal their entire accepted C098 library JSON records after changing only the supplied `source_path` from the short library-test label to the actual source path. Descriptor bytes, emitted-module bytes, effect/call-edge provenance, limits, assumptions and resource facts are unchanged. Incoming/Computed have47 static effects and one root-to-body edge; Latched53/one; Dyadic59/five. Only Dyadic has actual reached constrained-FP arithmetic edges. Actual module sizes are31,781/31,782/32,541/33,430 bytes respectively. Fixed IR allocations are72/72/80/100 bytes, separately from layout/event bookkeeping and with no physical stack-byte admission.

The three request refusals exactly equal their C098 library JSON records after changing only source-path fields. Their requests are4097frames/0events,1frame/4097events and0frames/1event. Each is violation/not admitted with MQC-P0001 and JSON only on stderr.

The remaining human stderr lines are exactly:

- `error: --analysis, --analysis-frames and --analysis-events require analyze`
- `error: --analysis-frames and --analysis-events require --analysis processing`
- `error: LLVM completion emission requires a completion declaration`

Each ends in one newline, has empty stdout and contains no processing JSON envelope. This preserves the distinct argument/setup error routes.

The28 raw stdout/stderr files total124,183 bytes. Their sorted relative-path map `{name:{sha256,bytes}}`, serialized with `json.dumps(map, sort_keys=True, separators=(',', ':'))` and UTF-8, has SHA `61d17da73734547c7bd0fbc13f052e4fac72f7e65b28d12d4d39978107951aed`. The receipt carries each CLI stream/result binding and the exact fresh/combined report maps.

## Aggregate and limits

The report maps support23 retained negative-control observations plus4 fresh =27 observations across25 distinct private controls:3Violation/22Unknown distinct, or3Violation/24Unknown observations. The two duplicated labels are DYNAMIC_ALLOCA and EXTRA_FIXED_ALLOCA. The retained finite-helper positive stays separate. Three retained integration methods plus six retained private methods and one fresh private method give ten passed methods across qualified runs, while C098's old failed harness remains failed. Fresh command counts are15 across build/test;18 includes C098's original three. Root separately verifies those process records and final gates.

All11 fresh processing-report JSON records (four allocation, four CLI positives, three CLI request refusals) retain schema/version1, `static-emitted-sites`, and false physical-stack/machine/image/runtime/WCET flags; optimizer evidence remains unestablished. These are source/emitted-IR analysis and CLI compatibility results. No LLVM object generation, emitted DSP link/load/host/audio execution, new transfer/model campaign or performance qualification is established by this review.
