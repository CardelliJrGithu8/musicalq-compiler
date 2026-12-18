# C010 independent review

Status: source, independent oracle/tests and protocol accepted before execution; post-execution acceptance pending. No frontend, compiler, evaluator, build, test, generated module or timing execution was performed by this reviewer.

## Declared dual-host cooperation boundary

The exact pinned public host is `musicalqlang::host` at `63963bbcaf10b6cf01e1df1909239981d4a192a1`. Its native `Module::load` requires the six base `aud_*` exports; the event extension requires both additional names together. `Requirements` is twelve u32 words (48 bytes, alignment 4); `EventRequirements` is five u32 words (20 bytes, alignment 4); `Event` is offset/index/value (12 bytes, alignment 4). Requirements admission checks ABI version 1, state alignment 4, supported word-sized state storage, max_frames 4096, parameter_count at most 1024, at most one input and exactly one output, zero scratch/latency and sample-rate endpoints 8000/192000. Source evidence: pinned `src/host.rs` lines 7-63, 134-179 and `src/backend.rs` lines 12-38, 733-765, 776-843.

The chosen C010 slice is a validation-only dual-host harness. It generates one compiler `mq_*` module and one exact-pin upstream public `aud_*` module from the same inspected Program, then loads each with its existing native host. Both paths must independently match the frozen oracle. Production compiler emitters, CLI, pin and ABI remain unchanged. It does not make compiler `mq_*` modules publicly loadable, generate compiler `aud_*` exports or claim a public adapter. Merely obtaining expected symbols or query words does not prove processing cooperation. The private host continues to require its full exact semantic Plan descriptor; public `Module::load` does not consume that descriptor.

The no-delay public state header has four words: magic, prepared frame capacity, raw sample rate and upstream identity. Public persistent-state words and parameter words follow the header in Program order. The harness must check requirements before exposing those ranges through raw public exports. Upstream identity includes size plus a 20-bit name/layout fingerprint, not an exact semantic Plan identity; defaults and graph operations are not fingerprinted. C010 may use it only to check the chosen public layout, never to weaken private exact identity admission. Delay/ring/extended state layouts remain outside this slice. Pinned source: `src/backend.rs` lines 137-203, 270-289 and 799-823.

Successful preparation restores state and parameter defaults. Reset restores persistent state and preserves parameters. Release invalidates prepared state by clearing magic. All whole event batches are validated before processing/mutation; events at the same offset are applied in supplied order before that frame. Processing status classes are 1 for state, 2 for frame capacity, 3 for buffers and 4 for events. A zero-frame call with no events holds state/parameters/output and caller MXCSR. Invalid events must leave all storage unchanged. Raw export tests are required where the public Rust host cannot expose storage or reach malformed pointer cases. Pinned source: `src/backend.rs` lines 743-765, 799-827 and `src/host.rs` lines 263-395.

The compiler's established numerical contract remains the stronger exact-word, per-operation binary32, masked nearest-even FTZ/DAZ policy and full caller MXCSR restoration on normal return. This gate must not weaken it to upstream tolerance comparisons or substitute upstream generated numerical results for the oracle. The pinned public backend masks/sets the same processing control but skips its switch/restoration when caller control already matches 0x9fc0 after removing status flags; that path can accumulate caller status flags. Full status restoration is therefore asserted for compiler modules; public comparisons declare and check their own source-derived conditional behavior. Six caller modes must include 0x9fe5 to expose this difference. Selected arithmetic NaNs may use an explicitly declared class-only policy; selected payload/raw state values and finite results retain their stated word checks. Raw preparation's integer word checks distinguish invalid float arguments without FP execution; the public Rust host separately evaluates its sample-rate admission expression. Pinned source: `src/backend.rs` lines 262-267, 803 and `src/host.rs` lines 221-225, 404-409.

Optional eventless/half-extension public loader fixtures may strip the original COFF export directives and explicitly relink selected names, preserving original code/unwind sections. The reviewer must separately inspect actual PE export presence/absence and must not treat the upstream backend's original eight-export image audit as proof for the altered fixture.

## Frozen held-out oracle

`held-out.aud` SHA-256: `517b84777dad922f83f085a0c6218153a48d3dc64a390ccdf14d4d6a6216a8c3`.

`held-out.json` SHA-256: `9089d5d3e97833f39f49673fc1ca3db78be7c95a9a064fe1f183189aad349867`.

The new 16-frame source combines a root F32 recurrence with two typed voices, each with I32 count, Bool flip and F32 memory. Five parameters are the two voice-major note pairs followed by one shared gain. Thirty-three ordered events include repeated changes to the same on/gain parameter at offsets 8, 9, 13 and 14. Six independently fixed partitions include whole, individual, irregular, leading/trailing and internal zero-frame calls. The JSON binds all 16 inputs/outputs, all 112 post-frame state words, all 80 post-frame parameter words, defaults/final state and parameters, every pre-rest body output, rest predicate, intermediate ordered fold and a primitive rounding trace.

The oracle uses exact signed rational significands and integer quotient/remainder rounding. Every addition and multiplication rounds separately to 24 significant bits with ties to even; a rounded significand carry advances its exponent. Exact zero addition is negative only for negative-zero plus negative-zero; multiplication zero sign is the XOR of signs. Negation and selection copy raw words. Count conversions are exact for the small integers in this timeline; count increments are wrapping raw i32 words and Bool is canonical 0/1. All primitives are finite normal or signed zero, so this held-out oracle does not need arithmetic NaN, infinity or subnormal rules. Six standalone rounding/sign anchors are fixed in the JSON independently of production execution.

Hand-derived anchors additionally check the recurrence transcription. Frame 0's voice outputs are 1/16 and -7/32; their fold is -5/32 and the root output is -5/64 (`0xbda00000`). The two next memory words are 1/32 and -1/64, and the root next tail is positive zero. Frame 2 reads voice memories 11/256 and -11/512. The first body rounds `90112 + 11/256` to `90112 + 6/128` (`0x47b00006`); the second rounds `40960 - 11/512` to `40960 - 6/256` (`0x471ffffa`). Their sum is exactly halfway between two words at exponent 17, and ties-to-even yields `131072 + 2/64` (`0x48000002`), then the root halves it to output `0x47800002`. These calculations independently expose wrong rounding, expression regrouping and using updated state before output.

A second arithmetic inspection used a different rounding criterion: decode each declared result and its adjacent binary32 words, prove the exact rational primitive lies between their midpoints, and require an even low significand bit at a midpoint. This uses no normalization/quotient encoder. It checked every stored primitive relation, zero-sign rule, selected word, active fold and root result, then every old-state-dependent rest/hold/commit and post-event parameter row. All 16 output words and all 112 state words agree with these local interval proofs. This was rational data inspection, not frontend/compiler/generated execution.

Frame 4 demonstrates old-state rest freezing the first voice while the second advances. Frame 6 rests both voices yet the root effect advances. Frame 8's ordered on=1/on=0 pair still runs the first voice because old flip is false; frame 9 then freezes it. Frame 9's second voice receives on=0/on=1 and drive=0, so its selected body output is negative zero; the +0-seeded fold becomes positive zero. Frame 10 distinguishes a raw negative-zero drive from the selected positive-zero body output. Frame 14's last shared gain change wins. Large and adjacent inputs at frames 2, 3, 6 and 7 expose per-primitive rounding and old root/voice state reads.

The independently derived final state is `[0xc386fde1,0x0000000a,0x00000001,0x400c90e0,0x0000000a,0x00000001,0xc00cc2d6]`. Source validity at freeze is inspection against the candidate syntax/frontend, not a successful compilation. This finite witness does not prove universal public ABI compatibility, arbitrary numerical/voice behavior, memory validity for arbitrary raw pointers, complete allocator correctness, performance, native DAW/KEEL loading, listening, cross-platform execution or hard realtime.

## Review pending

The eight independent test bodies have now been inspected before execution. The second effect source has one F32 memory recurrence and parameter gain; its oracle represents all samples/state in integer units of 2^-24, asserts integral halving and exact representability, and directly encodes binary32 words. The frozen complex witness transcription retains both original hashes and all input/output/state/parameter/event/partition arrays. The trace exercises mq Tick/Block, both buffer forms, public event/splitter/in-place routes, all caller modes and each partition, checking full raw state/parameter words at every boundary and zero-call holds. Public control/status differences are explicitly checked rather than hidden by tolerance comparisons.

Additional tests inspect reset/reprepare, late invalid event batches, both capacities, raw lifecycle/status precedence, allocated-storage overlap/alignment rejection, genuine extension absence and half-pair loading, layout/fingerprint limitations, sample-rate endpoints and maximum frames. Unsafe witnesses use adequately allocated storage; deliberately overlapping/misaligned pointers reach inspected guards before access. No test imports the shared Plan evaluator or derives its expected outputs from public/module execution. The existing compiler exact Plan rejection remains explicitly asserted. This source review finds no material blocker in the current test bodies; support helper, declaration, recorder/validator and the final pre-execution marker remain pending.

Acceptance requires immutable source/fixture binding before execution, retained attempts/logs/artifacts, actual assertion success and post-execution verification against the frozen oracle. No acceptance marker is issued by this initial oracle/test review.

## Final pre-execution acceptance

`SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION`

The declared bounded dual-host cooperation campaign is accepted for execution with no material source/protocol blocker. Compiler production files, dependency pin and CLI are independently byte-checked against the declared accepted C009 base; all 664 inherited generated comparison paths are enumerated from its immutable record. The selected new helper, eight independent tests, frozen source/JSON/transcription, original public audits, derived-object provenance, PE/COFF parser, declaration and experiment, recorder and strict/historical validator are inspected. The historical-mode current-pin/production check was corrected before this marker; exact old upstream Git objects and retained evidence remain mandatory. No criteria were weakened and no compiler attempt was executed by this reviewer.

The parser checks original/derived machine, timestamp, section bytes/properties, normalized primary/auxiliary symbols and resolved relocation semantics; only .drectve removal is admitted. PE checks bind real export sets/counts/placements, absent imports/init directories, read-only executable sections, mapped sorted runtime-function ranges and permitted unwind structures, and processing-export unwind presence. Original eight-export images retain their bound upstream /Brepro/debug-marker policy; derived six/seven-export images require timestamp zero and independently allow retained hidden event-function unwind entries. Require actual lowering, no event loss/fallback and pinned tool versions. These are selected structural checks, not a native-code sandbox or universal binary verifier.

Source freeze population: 76 files. Aggregate SHA-256 over sorted `relative_path:sha256\n` entries, matching recorder source_paths order: `e02b25e350fd4ca6044232d03641e0aafb7d0ab51a752d044dc682cc9ff4af80`. The recorder adds the immutable review snapshot to that population before execution. Current individually reviewed new-boundary identities:

| File | SHA-256 |
|---|---|
| `tests/host_cooperation.rs` | `bb8a02f9470bad6dddc0e52fff4a1ce23e1079b622a9f8112741f34e4e8b7448` |
| `tests/support/cooperation.rs` | `c2dcaf8729725cb986fd8613c2811729c0967d71c91b328d2c5565c24831340d` |
| `tests/fixtures/cooperation_held_out_data.rs` | `f0d1e7feb6bcc934f465c78e9a0d03c06ed3ec0aabf70ec7a77bafcc44ec8a72` |
| `examples/cooperation_effect.aud` | `a95c284968d50b55f907db2effdda24e6bdcc9e798a4e7465e4e6a54b5bb1e93` |
| `scripts/cooperation_artifacts.py` | `3dfca244b38e6f2d49a5e75fa0a0692c240984caabfc7cd0cdc3e75a59b193ec` |
| `scripts/record_cooperation_validation.py` | `3331c4053ab676d1ad48fe5a9cb7998f3a921e5274dc4170a546a93897ba2213` |
| `scripts/validate_cooperation_validation.py` | `f9a22c5feaeaaaf0186ed207810815ba0f3fc9e028f27f9d83572eba2330d3fd` |
| `scripts/evidence_integrity.py` | `b0a54cd30038041d4e96715d2fa00cff99ad26ea8ef57505f7c2408ce062a3f1` |
| `docs/development/C010/EXPERIMENT.md` | `da8459fe29ff9247ef2518bdf4494f33a67e7145c423510aa3a5ddf352678d3b` |
| `docs/development/C010/declaration.json` | `7b97bb7e379946fce97cadc1970e8b1f19e85951323fdc79e17cd0716c324a73` |
| `docs/development/C010/CONTRACT_AUDIT.md` | `f13b75aa80cb2290c546794dc868c58fdf9a5f7e20e54441f9cee540d300d8f1` |
| `docs/development/C010/held-out.aud` | `517b84777dad922f83f085a0c6218153a48d3dc64a390ccdf14d4d6a6216a8c3` |
| `docs/development/C010/held-out.json` | `9089d5d3e97833f39f49673fc1ca3db78be7c95a9a064fe1f183189aad349867` |
| `docs/development/C010/evidence/historical-executables.json` | `a8b19b389fafdae91d8c329fed13d7186ee590791fdf7f6fca7880a6b7b3a2d2` |

Post-execution acceptance requires unchanged source/oracle identities, retained failure/success logs, actual 68-test assertion success, all 664 byte comparisons, all 12 actual public builds with no fallback, all 18 actual PE reports and three unchanged section/relocation derivations, strict historical/executable integrity, and independent retained-byte/result inspection. A failed build/assertion/integrity check rejects the attempt and must remain preserved. No complete language/public ABI parity, compiler-generated aud exports, performance, DAW/KEEL, listening, cross-platform or hard-realtime conclusion is accepted by this source marker.

## Attempt 01 rejection and renewed pre-execution acceptance

Attempt 01 is `REJECTED_RETAINED`: the new comparison fixture creation failed with `COFF section data overlaps headers`, before the eight cooperation tests reached their runtime comparisons/status assertions. The inherited groups 10/8/13/8 passed; later groups did not run because Cargo stopped. This failed campaign is not accepted cooperation evidence. Original failed log/status, pre-execution hash/review, all failed source copies and all produced artifacts remain bound and unchanged.

Independent raw-header inspection confirms original .bss logical length4 with PointerToRawData0, no relocations and flags0xc0300080; objcopy materializes the same four zeros in the derived file. The former parser read the COFF header as section data. The repair normalizes only pure uninitialized storage: no initialized/code flags, no MEM_EXECUTE, no relocations; any physically stored bytes must be zero. Logical length/flags/virtual fields and symbol/relocation semantics remain equal; every initialized/executable/constant/unwind byte remains exact. This corrects format interpretation and does not alter audio, numerical, identity or runtime acceptance criteria.

The three fixture factories now cache Result so subsequent tests retain a first fixture error instead of rebuilding and overwriting its partial files. No oracle/default/assertion/production/pin change was made. Only `scripts/cooperation_artifacts.py` and `tests/host_cooperation.rs` differ from the first reviewed source freeze. Read-only repaired parsing accepts both retained object pairs (effect seven retained sections/26 relocations; held-out twelve sections/36 relocations) and all eight retained original public PE8 images. Every failed-source/artifact hash still matches its rejected status record. No report file was rewritten, compiler/test rebuilt, DLL loaded or timing run by this reviewer.

`SOURCE_PROTOCOL_ACCEPTED_BEFORE_EXECUTION` renewed for a fresh numbered attempt. The 76-file source_paths aggregate, using recorder Windows pathlib order preserved in the JSON insertion order, is `9a3bdc77e2c36f7e0bd74922cc66bff5b6b1b0d22e06fe4dda3e35b42e48feb0`. Revised source identities:

| File | SHA-256 |
|---|---|
| `scripts/cooperation_artifacts.py` | `fc59d5e47735e830e50cba3f2fcbc7c0167ae8a65d07fedbdde6779b7ed73a9d` |
| `tests/host_cooperation.rs` | `ff1ac506a2e7f2711d8794e93c1821e276b14da70c556d294430ebd793f4d9ae` |
| `docs/development/C010/evidence/attempt-01/ROOT_CAUSE.md` | `e6eda2425cd20f5bf559d1127082ad1cf3522c8f571f26db260459d7bd2ae5ed` |

No material pre-execution blocker remains for the unchanged declared gate. Frozen source/JSON hashes remain original. Post-execution acceptance remains pending a complete passing fresh campaign and retained-byte inspection; all scope limits and stopping/retention rules still apply.
