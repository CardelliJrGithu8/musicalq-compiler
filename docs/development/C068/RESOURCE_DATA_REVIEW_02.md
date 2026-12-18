# C068 actual resource, usage and preservation review 02

Status: **ACCEPTED** for the retained two-campaign compile/assembler evidence. Method: JSON, raw stream, directory, regular-file length and SHA256 inspection only. No project import, helper, oracle/model/test replay, compiler, assembler, auditor, host or native code was executed by this reviewer. I authored context02/qualifier02 and the oracle; this is a separate inspection of actual retained facts and accounting, **not an independent source-algorithm or oracle-semantic acceptance claim**. Peers review those sources and the COFF data.

The first actual Cargo campaign remains **2 passed / 1 failed**, with exit101 and its original failure/streams preserved. It is not an overall PASS. The successor's raw stdout names only `c068_original_event_object_matches_trusted_assembler` and records **1 passed / 0 failed / 0 ignored / 0 measured / 50 filtered out**. Its command exits0 and selects that one method with offline/locked/library-only Cargo, one test thread and the fresh build/output/temp roots. Retained command time is11.459861600014847 seconds; the campaign receipt time is11.462273499986622 seconds. The receipt correctly combines **two retained passes plus one fresh pass = three qualified methods**, with prior_campaign_passed=false. No two previously passing methods were replayed. Root's retained verifier reports `C068_RETAINED_COMPILE_DATA_VERIFIED`; this review does not substitute for the separate object/assembler data review.

## Usage and final gates

Both actual usage-tool records report ordinary permission=true, used35% / remaining65%, reset1793135604, and no percentage floor. Their UTC strings independently convert to their recorded epochs and agree with their separate build contexts:

| Campaign | Actual observation UTC / epoch | Declaration age | Pre-Cargo age | Final age |
| --- | --- | ---: | ---: | ---: |
| 01 | 2026-10-21 05:02:45 UTC / 1792558965 | 6 | 18 | 109 |
| 02 | 2026-10-21 05:20:09 UTC / 1792560009 | 7 | 20 | 44 |

Every assessed age equals checked_at minus observed_at, lies within0..300, and precedes the same unexpired reset. Assessments retain the current no-floor policy ID, ordinary permission, eligible=true, reasons=[], null percentage minimum and false standalone execution authority. The65% values are metadata, not thresholds. Both FINAL_GATES records contain **source_history, resources and usage**, and both error arrays are empty, including the failed first campaign.

## Shared caps and actual capacity

C068's original holds remain charged **once**, totaling1,388,445,696 bytes. Required free capacity is **C111,062,845,367 / D4,294,967,296 bytes**, unchanged for the successor. The later recorded minimum across the inspected before/final campaign samples is **C187,462,402,048 / D1,251,440,353,280 bytes**, above those requirements. All inherited holds remain in the resource tables; there is no new Git hold or cap.

| Scope charged together | Actual physical bytes inspected | Original cap |
| --- | ---: | ---: |
| source01 + source02 + source03 | 2,019,650 | 8,388,608 |
| build01 + build02 | 159,124,098 | 1,073,741,824 |
| temp01 + temp02 | 0 | 268,435,456 |
| H68 + PD68 + A01 + A02 | 2,154,608 | 33,554,432 |
| .py/.rs source copies in H68/PD68 (recorded final) | 498,989 | 4,194,304 |
| ROADMAP.md at inspection | 107,945 | 131,072 |
| Cumulative Git growth from the same C055 baseline | 20,479,758 | 33,554,432 |

Source root lengths are650,735 / 684,336 / 684,579 bytes. Build root lengths are79,566,145 / 79,557,953 bytes. The receipt's final aggregate sample is2,064,119 bytes; the later physical total above includes subsequently written receipt/verification records. Physical Git bytes167,450,020 minus the inherited146,970,262-byte baseline equal20,479,758, matching the resource records. The32MiB allowance is cumulative, with additional_git_cap_bytes=0 and additional_git_hold_bytes=0. These are regular-file length inventories and recorded free-space observations, not allocated blocks, reserved capacity, peak resource use or a forecast of later packaging.

## Preservation and identities

I physically checked all **five old attempt roots:178 files / 81,304,192 bytes**, plus **13 fixed post-failure records**, against FAILED_BASELINE_02. There were no missing, extra, length or SHA mismatches. This includes source01's failed partial staging, source02, the failed A01 raw evidence, build01 and temp01. The earlier stage/freeze failures and their explicit provenance correction remain preserved. The new freeze contains1,034 pins and97 consumed inputs, retaining **all958 old pin mappings unchanged**; both acceptance records bind their respective freeze hashes. This is a bounded current-attempt review, not a replay or broad re-audit of older proofs.

The C068 native root is absent. This slice adds no DSP execution, machine admission, generated DLL link/load or finite end-to-end profile. Later archive/checkpoint forecasts and final preservation checks remain closure work.

| Reviewed record | SHA256 |
| --- | --- |
| H68/FAILED_BASELINE_02.json | df9cefee74683affea3314e27fe88982b8f322f0a6d32c3da5433f4f918b2d80 |
| H68/SOURCE_FREEZE_01.json | 3c473e6c6833e870bb37dfe5a3622b620aee6aa7993775937c30f9125ae2dac1 |
| H68/SOURCE_FREEZE_02.json | 41ad10c17c89be75d36956868b285f8673dd5d2d80fb2e49659f3a90ffd774a6 |
| PD68/SOURCE_ACCEPTANCE_01.json | c98b4686644118d458775b63d8f9307cfaaa3118ca9cc6d7f010e82d8fa326c7 |
| PD68/SOURCE_ACCEPTANCE_02.json | 99cef182bb3e7cf7824dd07042bedb708a124b5d0557f0a0d9efdfca2c33ec05 |
| H68/BUILD_CONTEXT_01.json | ff0b19214a2c299457c0281c1d7b9428df22f4c8dd37caa1f6e8da76b011912c |
| H68/BUILD_CONTEXT_02.json | 0d6dbcaa0bfc62cbb9eca487f086829a8cceb5b1c415c96a916bd12b4771fd64 |
| H68/USAGE_BUILD_TOOL_01.json | 38bf7049c2a25dc3c0f160c12e68e3bdf26b2c56dda507cf72eeeb37539d774b |
| H68/USAGE_BUILD_TOOL_02.json | 05fb8fd9949e7693caf99288934994e852d0deb6d7d869dc96250236b8990ccb |
| A01/FINAL_GATES_01.json | 8173ea0d45a6f1336507f4c87a8bbd92b03aa5a186bf3ea855ffb1dbb283fbb2 |
| A02/FINAL_GATES_02.json | 969b9554e22dc6d39b5df1d9356006d515b1f8dbdc542c62245c3a9ba874503b |
| A02/RECEIPT_02.json | 26c18c052f09a14baf02a63e9f752adee11af270a84c0bff3387888f190f75b9 |
| H68/VERIFICATION_02.json | f3271d576e9c3d3cd97abddeff73195c35d98497c19ab9e3a5a39066ac020494 |

H68=`artifacts/development-C068`, PD68=`docs/development/C068`, A01/A02=`artifacts/checkpoint-C068-01/02`, under the primary MusicalQCompiler checkout. No resource, usage or bounded current-history blocker was found.
