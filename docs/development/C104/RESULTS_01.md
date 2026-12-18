# C104 default internal LLVM static construction results

Status: C104_SELECTED_STATIC_CONSTRUCTION_PASS

The unchanged C102 four-voice MathVoice source now completes default internal LLVM emission and static object/DLL construction against the held C101 compiler and pinned frontend libraries. Nine fresh bounded commands pass: one Rust harness build, one harness invocation and seven explicit LLVM jobs. There is no compiler-library/frontend rebuild, production source change, completed-campaign replay or unchanged producing retry.

## Actual construction and literal data

The Rust build produces a 1,651,712-byte harness EXE, SHA256 `9c1f05d9fcadff4a888b51e1a9a84a930e5c1b98532b5d20e8ffe7d7f9c02fed`, and a 21,082,112-byte PDB, SHA256 `be1cd243d00a141716719740cf3b523d21b32828f78786d95bbaf5027b9f4800`. These are compiler-side harness artifacts, not emitted DSP execution evidence.

The one harness invocation performs one frontend compile, Plan lowering, module descriptor construction, default LLVM emission, query construction and Plan dump each. Its report is exactly the retained 2,627-byte stdout JSON. Actual Program/Plan observations are 313 nodes/values, 331 context words, 17 parameters, 16 typed persistent slots and 16 ordered commits. Input, tables, delays and completion are absent. Raw defaults/types and all eleven Program/Plan joins agree with the source/C102 package. The observed 313/331 counts are not historical goldens or physical machine-stack bounds.

The exact four-file emission population is:

| File | Bytes | SHA256 |
| --- | ---: | --- |
| `llvm.descriptor.bin` | 5,424 | `af9363c9766b8fc198f91c18b2109653e0f6f0f400cb06324e5570dda645bd20` |
| `llvm.ll` | 178,128 | `5f8418a2fea77183a00ffd33b342f518316d637a83408dab99026583a0d95a30` |
| `llvm.plan` | 11,582 | `d409bf33b53733a9f53741a8973c004517a7867eba6df7fa47893e5abba7ea72` |
| `REPORT_01.json` | 2,627 | `1612d9998da78d9c810317d920d49b0cb0d88bfb3d0d6e62ea93ff061e91a3fd` |

The descriptor contains a 64-byte header and 5,360-byte v3 identity. Independent retained-data reconstruction of every Plan instruction cell, type/default vector and ordered commit matches its complete identity bytes. The LLVM module is the 161,719-byte default kernel followed by the exact 16,409-byte query; its uppercase descriptor escapes match the binary descriptor byte-for-byte. The intended/textual definitions are `mq_tick_v1`, `mq_process_v1` and `mq_query_v1`.

Both predeclared copied-byte controls reach their exact typed boundary with no extra SUT call: descriptor header byte 0 changes `4d` to `4c`; the embedded-query escape changes `\4D` to `\4C` at the sole changed ASCII byte, offset 161,773. Actual changed bytes, hashes and causal verdicts are retained. These controls qualify the two metadata-comparison boundaries, not executable semantics.

## Seven bounded LLVM jobs

The explicit jobs are clang/lld version captures, O3 object compilation, O3 optimized-IR retention, object disassembly, DLL linking and linked-image header/export/import/unwind capture. Actual banners report LLVM 22.1.8. Every actual argv, executable pin and explicit environment matches the frozen construction plan. The default route remains one compilation unit with legacy literal/division options, baseline x86-64 target, disabled FP contraction and the existing deterministic link flags.

Both clang production jobs retain the same 127-byte target-triple override warning, SHA256 `793f0c0ba4b8b52887aea899b08f52fe3f13e98a3c20dcec498ceabe5702faba`. Other static-tool stderr captures are empty; this is not a warning-free build claim.

The exact final flat link population is:

| File | Bytes | SHA256 |
| --- | ---: | --- |
| `llvm.obj` | 17,973 | `c2e269c044ed30999cf9412d65d25a20e150d5f81680f37d76da5b7fcce3c143` |
| `llvm.optimized.ll` | 144,245 | `d9e9676c7892d2dcb31516a9df362beb3d3f199249e57fe98ade292a2604a749` |
| `llvm.dll` | 18,432 | `52924114c99b4d3d3679a55e99fce128543acc2a105db271afa0043873008347` |
| `llvm.lib` | 1,682 | `71cb872f059bb70dc418899cb305c66d87ceb8846dc926486ce18cc108ec5177` |

The accepted dependency/output DAG preserves existing output identities at every edge. Object/optimized-IR jobs consume the accepted emission; objdump/link consume the accepted object; readobj consumes the accepted DLL. Read-only jobs add or change no link output. Version maps are empty, object adds OBJ, optimized-IR adds its text, link adds DLL/LIB, and readobj preserves that four-file map. The captured no-call-token and three-export/no-import checks are tool diagnostics, not complete artifact or image admission.

## Independent data reviews and fresh gates

The three actual-data corroborations are [build](../../../artifacts/development-C104/ACTUAL_BUILD_DATA_REVIEW_01.md), SHA256 `317b7f61bd71fea6f20a9097549c4025f4c554b4a2e8057f87fb7b149966e313`; [emission](../../../artifacts/development-C104/ACTUAL_EMISSION_DATA_REVIEW_01.md), SHA256 `ecf1025a3788d8aa3624cb380d937c53eec3672996ed2d8efae28bb07edb514d`; and [artifact process/DAG](../../../artifacts/development-C104/ACTUAL_ARTIFACTS_DATA_REVIEW_01.md), SHA256 `b9040417086bbe57b327d4107b54d3335c5b45195f4e4fe36fb8597ba56e7b3a`. Each accepts its bounded data scope without findings and states authorship limits: the reviewer authored the original delegate/comparator, not the emission harness or operational resource-03 launcher. Root supplies separate source and actual-data checks; these reports do not self-certify the delegate implementation.

Every command exits zero with no timeout, overflow, process or cleanup error. Build cleanup requests termination of its remaining Job child and verifies cleanup. Emission and all seven LLVM jobs reach zero active processes naturally, with no termination request. The final phase usage ages are 177, 72 and 206 seconds respectively, within the 300-second bound; separate fresh actual contexts use reset 1793382055, ordinary work allowed and no percentage floor. Full source/history, resource and usage postchecks pass in all three phases. Final artifact-phase free C is 91,977,203,712 bytes and output accounting is 11,583,175 bytes within 16 MiB.

The [resource-03 policy/results](RESOURCE_RESULTS_03.md) and [accepted source authority](RESOURCE_SOURCE_REVIEW_03.md) remain intact. Their earlier storage refusals are preserved historical observations. The C104 minimum remains 81,584,943,005 free C bytes and 4 GiB free D; all retained files, occupied margin, physical caps, active C104 96 MiB and the full 64 GiB contingency remain charged as specified. No threshold is lowered to fit the later actual sample. Prior resource, traversal, source-loader and checkout-selector failures remain retained; no past policy/result is rewritten.

Each producing phase's operational process records its initial full retention verification of 11,677 files/4,623,030,240 bytes across 41 domains. Later checks reuse only that process's unchanged namespace/device/inode/size/mtime observations. This is neither cross-process cache reuse nor protection against malicious timestamp/identity restoration. The independent actual-data reviews do not repeat the old bulk hash.

## Evidence boundary and C105

C104 ends at emitted source and static object/DLL construction. Artifact, machine, image and runtime admission flags remain false; reference ticks, host calls, generated DSP executions and benchmarks are zero. No automation schedule or audio output is evaluated. Runtime coverage remains eighteen selected finite profiles and zero complete Legacy18 cells.

C105 should admit the exact three-export artifact family and its physical frame/unwind boundaries through existing COFF/PE and canonical audit helpers, joining complete relocated text, descriptor/literal bytes, exports, padding and runtime metadata. A separate bounded complete linked-image listing is needed: C104's object listing covers only tick/process and cannot supply linked-address or query-function evidence. The [source-grounded next-slice note](NEXT_ARTIFACT_ADMISSION_SCOPE_01.md) predates this capture; its unattempted construction status is historical. Machine semantics, linked-image admission, host/runtime correctness and any performance experiment remain separately gated before evaluating the frozen C102 schedules.
