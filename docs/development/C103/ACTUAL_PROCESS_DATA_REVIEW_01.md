# C103 actual report, comparator and process data review

Status: C103_ACTUAL_PROCESS_DATA_ACCEPTED

Findings: none. Two primary commands completed: one standalone Rust inspector build and one actual Program/Plan inspection. Acceptance is limited to this source/metadata join and comparator/process evidence. No generated DSP, reference tick, artifact/image/host admission or benchmark result is added.

## Retained bindings

| Record | SHA256 |
| --- | --- |
| `SOURCE_FREEZE_01.json` | 0fef99ea790894090aa2cee648da21ee6673abfdcaa3d5cd29dc33b645810b98 |
| `SOURCE_REVIEW_01.md` | d67b4c8e0f15223c4d6cc0c5466046ebea9a37947f851763316083d30c0a940f |
| `H103/INPUTS_01.json` | 2c19052a3e33332ce6137bece4182d95de921d3dc39b037dd7a24dcdfebd882f |
| `A103/build/RECEIPT_01.json` | 03174d9b57657e33619b8f7df0606cc7e3b9b5a02cd5f4e453694ff696ef5315 |
| `H103/BUILD_POSTCHECK_01.json` | 17cd98dd9175a04f9a7ea51816fd76aa464423850023a5e2c720b1c2f0563a5c |
| `A103/inspect/RECEIPT_01.json` | fd2bdff7b29ce9188ae81b0e951d456e73aafdad5877f961ef115c6026923b48 |
| `H103/INSPECT_POSTCHECK_01.json` | b455bbc87dbdfcc3cff1ed06742945c338eb064201b61faa6bdbb900d1a51346 |
| `A103/inspect/inspection.stdout`, 6,823 bytes | de94acf032bdf732be93617c2612fb7da59ee4cf53f13eddc9cce37f57eb4152 |
| `A103/inspect/OBSERVATION_01.json` | 565bc0e27b9e4064af4abdf2736b2d9789bc8245820120caea24be60182d79db |
| `A103/build/harness.invocation.json` / `harness.result.json` | 8430affa2b7978936b98e51f4ff5162109e75477a0c3a89ea45c3be6d73a55a1 / c9726ac6504e473e13d9fbf45910e307d8b3d392b2788539cfa1caaee121fbfd |
| `A103/inspect/inspection.invocation.json` / `inspection.result.json` | b2f19ac9a2bceaad97636d5bb4f39567ca19ae800a89ab5fb652b2d636bbb4f6 / 238c8bedebc0cdaf0bdfa202ae47cf65ba0af077c43b489553b9b040864f6b1b |

`H103`, `PD103`, `A103`, `B103` mean the existing development, documentation, checkpoint and build roots for C103. The actual runner remains `4afa507d67bd9d15778f333bc934d198505ea1a3c6603eda2d48a69c9d2cc55a`; inspector source remains `681bb06d7dbd26127180a39d1d504d419c490b3c41163546527cc2b203cf9e96`.

The two actual build files match the receipt and physical namespace: executable1,512,960 bytes/SHA256 `cb1c0a277de91907fa96f4f1bb5f12698cf061a8044d84375564e3bb1db216da`; PDB20,819,968 bytes/SHA256 `d6ee4f9cd751fe450d3cd745b5223d961880fec7161b83d6c923ec7982a7be31`. Total22,332,928 bytes fits64 MiB. The exact two held dependency roles remain compiler rlib `a3596a945cbbb6b4e793b896ad1eab9dc665fc6a84a27993a34184164baf3c98` and frontend rlib `ce560e4885e66b84512739c0b0bb5a588cb931ee37b26c7b0e108b437003353d`. No compiler/frontend library rebuild or Cargo invocation is present.

## Actual source/Program/Plan data

The single newline-terminated JSON object is below1 MiB and has the exact contracted top-level and nested key sets, scalar types and authority flags. Duplicate-key/nonfinite parsing was excluded with independent plain-stdlib decoding. The raw record and saved observation agree. Complete reporting is distinguished from the runner's independent field-match/inspection-pass verdicts.

The embedded source is the unchanged692-byte `examples/math_voice.aud`, requested entry `MathVoice` and pinned language revision `55551872c837bba9b8aef4390ea86ed459f607aa`. Actual17parameter and16state rows match the frozen C102 names, owners, declaration order, types and exact words. Parameters are all F32, source pitch12000 is `0x463b8000`, velocity0.125 is `0x3e000000`; source state repeats `[0,0,0,1]` with `[f32,i32,f32,bool]` types. Bool true is raw1, not F32 `0x3f800000`.

The actual group is `MathVoice.v`/`MusicalVoice`, four ordered members, voice-major note/state groups of four, shared gain index16 and bounded member output/rest IDs. Program and Plan have no input/tables/completion; Program delays/delay writes are absent. All persistent slots0..15 occur exactly once, in order, with correct Program owners and identical bounded value IDs in Plan writes. Initial vectors and persistent type views agree across representations.

Observed node/value count is313, output/sum ID312 and logical context331 words. These are actual reported values, not historical313/331 oracle assertions. The context formula is16+313+2 and existing FP mode40896/`0x9fc0`. No physical stack, emitted code, full expression-DAG or audio-result claim follows. Counters are one frontend compilation and one Plan lowering; emitter/descriptor/reference/host/DSP/benchmark counters are zero. The C102 role overrides and42events were not applied or evaluated.

## Three exact causal comparator controls

Independent recursive comparison with strict scalar types confirmed only the declared leaf differs in each copied actual report; all other fields remain identical. The actual typed boundary/reason and accepted verdict match the frozen control specification, with null error and zero extra compile/lower calls.

| Control | Sole change | Changed JSON SHA256 | Verdict SHA256 |
| --- | --- | --- | --- |
| parameter-name | `program.parameters[0].name`: `MathVoice.v[0].on` to `v[0].on` | 3e7b022c594f181ff08b06f92b4a8b6d528a79c038eec1b60a3f40190bd03d79 | ed35f07d6666935184271cf35d063377c4cfbf72ec95689ce2716457ff5ef086 |
| persistent-default-word | `program.states[3].initial_word`: `0x00000001` to `0x3f800000` | d28c0dd121d876cc37b85b18e6c6d09727bee8659428fe90542be56bc8956e2c | 09bd20008a2839ee56ebbf487a1100384694bbde945fefbcb2a5ed2a0e955014 |
| commit-coverage | `plan.writes[1][0]`: 1 to0 | b48309bc9a872197d74154e961a439515fbcc932aedee9d8f12e060fef7ca404 | 0789a38b2af4d5a2a1934cc7b09641b8bfdebec3a6f4b48e92117e33f977ddc9 |

Reasons are respectively `ordered Program parameter names`, `raw persistent source defaults`, and `exact ordered unique Plan commit coverage`. These qualify the metadata comparator, not compiler rejection or new inspected Programs. All19A103files are physically present, total357,556 bytes; the canonical sorted compact JSON map of relative path to `{sha256,bytes}` has SHA256 `72b39ab119ec1b7986ffd2162f872283b9baa9d97622850b34ad3dcf18ebd69f`.

## Actual containment, usage and postchecks

Both exact admitted command arrays exited0 with created/assigned-before-resume/resumed flags true, no timeout/overflow/process error and no handle-close errors. Primary PIDs were22536(build) and33172(inspect). Build produced empty stdout/stderr. Inspection produced6,823 stdout bytes and empty stderr, within the2 MiB COMBINED transport cap and1 MiB report cap. Recorded180-second primary/5-second cleanup bounds remain containment limits, not benchmark criteria.

At build primary exit the Job still reported one process, PID45300. Cleanup requested tree termination and verified cleanup without errors; this is not described as natural exit of all build descendants. Inspection reported zero active processes at primary exit, requested no tree termination and verified cleanup. Reported Job lifetime totals were6 and2, with peak committed bytes303,861,760 and2,404,352; these telemetry totals are not frontend/Plan/DSP invocation counts. The observed elapsed6.8727451s and1.2437619s are process-containment observations, not DSP/compiler performance qualifications.

The inspect receipt binds the exact clean build receipt/postcheck and unchanged executable/dependencies. Its usage context differs from build and was observed after the successful build postcheck. Reviewed invocation, immediate launch and final usage records have exact ordinary permission/reset1793382055, immutable actual context/tool joins and ages within0..300seconds (maximum88seconds in these retained records), with no percentage floor.

Both postchecks have `action_error:null`, `errors:[]` and the exact receipt/freeze binding. Their retained full before/after source reports cover1188physical expectations and exact C101107files/3,993,948bytes plus C10229files/418,114bytes. This reviewer additionally rehashed all48selected producing inputs and both used libraries; the full guard statements are retained actual evidence, not a claim that the reviewer reran the guard or personally duplicated all1188hashes. Resource postchecks and command samples are clean; new output totals964,690 and1,453,235 bytes, build22,332,928 bytes, all within declared pools. Required-C/D, inherited holds/RAM/commit/Job/Git and polling limitations remain unchanged.

The initial account-service query timeout remains `H103/USAGE_QUERY_TIMEOUT_01.json`,508bytes/SHA256 `64c9a5bebb20313132b1f189af263ee81798ac7aee58d4b82ddbd6de0ccbe00e`, recorded before a producing command. It is not erased or counted as a failed compiler/inspection attempt. Root's separate actual literal/process review is `H103/ACTUAL_LITERAL_PROCESS_DATA_REVIEW_01.json`,4,854bytes/SHA256 `58f8b79b0bf4bf0afb89cf1cc4e1c179f4bebde9156cd4691a510d46ec6bd8dd`.

## Reviewer scope

The reviewer authored the inspector/proposal/contract and earlier compiler/VM/harness work. This review independently checks actual raw data against Link's C102 package/source-derived facts, exact control deltas and Link's runner records; it does not independently certify the reviewer's own harness implementation. Root separately reviewed that source and independently checked these literal/process results. Only stdlib JSON/byte/hash/type/metadata comparisons were used here. No producer, project import/function, guard, compiler, inspector, reference/model, host/DSP, test, benchmark or SUT replay was run by the reviewer. All previous sources, component reviews and closed evidence remain unchanged.
