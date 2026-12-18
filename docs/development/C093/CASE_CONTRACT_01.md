# C093 literal event fixture contract

Status: C093_CASE_CONTRACT_SOURCE_READY

This contract freezes a finite, source-derived input and expected-output matrix. Authoring and review execute no project function, model, compiler, host or generated DSP. A later reviewed offline producer may serialize the literal effects and use the held C072 wire and reader for encoding, structural checks and exact comparison. Those checks add no runtime or model evidence.

## Authority and dependency boundary

The oracle is the three canonical Programs, the public ABI and lifecycle rules, and the literal effects below. It does not call C072 `modeled_stdout`, an emitter, decoder, interpreter or an earlier model result to obtain expected values.

| Canonical source under docs/development/C035/fixtures | SHA-256 |
|---|---|
| incoming.aud | 722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980 |
| computed.aud | ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9 |
| latched.aud | d52c6dc166a1e21411d39b0b9dfdb1b22155059cd570e74d34aee712fdd5b411 |

The selected held dependencies are `scripts/c072_public_cases.py` SHA-256 `2aefff314a13bb70bf8a393033f47b4aee54118d2475378166e2e4006b45e1d0` and `scripts/c072_public_reader.py` SHA-256 `177fdfe482e4e4fd1a9bd4736d2437e3f2de86c061cfe34af0a16a1d24c03a28`. The only wire APIs used are `record_words`, `encode_input`, `parse_input`, `check_summary`, `inspect_check` and `inspect_stdout`, plus the fixed field/array constants. Normal imports are pinned, use fixed origins and do not retarget old globals. The input manifest is `artifacts/development-C093/INPUTS_01.json`, SHA-256 `6278bc960ea9663c6720e3bcc927556c226493f2a81949a9cadc7e2932cc100c`.

ABI mechanics are corroborated by the maintained public API definitions and the independently authored `INDEPENDENT_ORACLE_01.md`, SHA-256 `32c3ffd9ad795e63ef2d96b42d74de3082d0b91b9d218f3b3fe69769f4d5797c`. That oracle is independent source review, not an additional evaluator. The retained C072 host remains unchanged; its process is never invoked here.

## Literal state and timeline

All words below are unsigned raw little-endian u32. Prepared headers are `[41554401,4,473b8000,fingerprint]` in hexadecimal at 48 kHz. Incoming/Computed public bytes are 44, fingerprints 12439219/12575451 in decimal, quiet at byte16, parameters20/24 and report28..40. Latched public bytes are48, fingerprint13207594, acknowledged states16/20, parameters24/28 and report32..44. Both guarded state backing areas contain48 interior bytes; Incoming/Computed slack at byte44 remains its carried decoy word.

Incoming/Computed default quiet is0 and default parameters are `[3f800000,40000000]`. Latched default acknowledged values and parameters are both zero. Prepare writes those defaults, clears report and installs the header. Reset clears ordinary state/report, retaining current parameters/header. Release clears only magic, retaining every other byte. Setters replace only the selected raw parameter and preserve the stored report. Reprepare writes source defaults and report0 with a 96 kHz rate word `47bb8000`. Host `reset_state` is a separate before-snapshot copy, used only on requests1 and2, first use of each bank.

| Token | on raw word | off raw word |
|---|---|---|
| P | 7f812345 | ffc54321 |
| Q | 80000000 | 00000001 |
| R | 7fc0beef | ff800000 |
| S | 00000001 | 807fffff |

The seven ordered event triples are `(0,0,7fc01111)`, `(0,0,P.on)`, `(0,1,P.off)`, `(1,0,Q.on)`, `(1,1,Q.off)`, `(3,0,R.on)`, `(3,1,R.off)`. The first payload is overwritten by the second before frame0. The four frame parameter pairs are P/Q/Q/R, in segments1/2/1. Audio for all successful frames is positive zero.

Incoming captures flags1 on its first frame, then3, with current parameter tokens. Computed captures3 on every frame with current tokens. Latched captures flags3 and prior acknowledged tokens, then commits current parameters: its four captures are zero/P/Q/Q and final acknowledged state is R. Therefore final Incoming/Computed report is `[3,R.on,R.off,0]`; final Latched report is `[3,Q.on,Q.off,0]`, even though its current parameters and acknowledged pair are R.

Bank0 processes the whole four-frame timeline. Bank1 processes rebased1/0/1/2 chunks: first three offset-zero events, an empty zero request, Q events rebased to0, then R at local offset1. Their final used public words and concatenated audio agree. Different backing slack/decoys are checked separately and are not forced equal. A fresh reset/one-frame probe distinguishes Incoming flag1, Computed flag3 and Latched previous zero tokens. The subsequent ordinary one-frame call reports `[3,P.on,P.off,0]` for all three Programs, which is then preserved by setters, zero calls and all later refusals.

## Frozen request inventory

Operation numbers are C072 ABI numbers0..9. Unless specified, selectors and unused arguments are zero, caller words cycle `[1f80,1fa5,7f80,9fc0]`, host reset is0, and status is0. Each row seeds distinct audio/events/query decoys; ignored state payloads never overwrite an unreset carried bank. Selected-bank state, peer bank, guards, untouched tails, parameter/report raw words and complete before/after images are all part of each expected record.

| ID | API / bank | Literal operation and expected result | Status |
|---:|---|---|---:|
|1|query /0|first bank reset; bytes48; descriptor `[1,48,state_bytes,4,2,0,1,4096,0,0,8000,192000]`|0|
|2|query_events /1|first bank reset; bytes24; writes only `[1,20,12,4,4096]`, preserving tail|0|
|3|completion_info /0|exact24; `[1,16,1,0,1,0]`|0|
|4|query_events /1|short19|1|
|5|query_events /0|bytes20, misaligned buffer|1|
|6|prepare /0|public bytes44/48, capacity4, rate48000|0|
|7|prepare /1|same, peer remains intact|0|
|8|completion_read /0|exact16, initial report0|0|
|9|set_param /0|index2, arbitrary raw word|2|
|10|process_events /0|whole4, all seven events|0|
|11|process_events /1|first1, first three events|0|
|12|process_events /1|zero/no events; NULL event/output pointers; preserve preceding report|0|
|13|process_events /1|next1 with Q events rebased0|0|
|14|process_events /1|final2, R events at local1|0|
|15|completion_read /0|whole final stored report|0|
|16|completion_read /1|mixed final stored report|0|
|17|reset /0|ordinary state/report0; current parameters R retained|0|
|18|process_events /0|fresh first-root1, first three events|0|
|19|completion_read /0|first-root report: Incoming1P, Computed3P, Latched3zero|0|
|20|process /0|ordinary1, carry P; stored report3P|0|
|21|completion_read /0|ordinary stored report3P|0|
|22|set_param /0|index0 <- S.on; stored report unchanged|0|
|23|set_param /0|index1 <- S.off; stored report unchanged|0|
|24|process_events /0|fresh zero/no events/NULL unused pointers; preserve all arrays|0|
|25|process_events /0|zero with one event|4|
|26|process_events /0|one frame, valid first event then late index2|4|
|27|process_events /0|one frame, valid first event then offset1 == frames|4|
|28|process_events /0|two frames, descending offsets1 then0|4|
|29|process_events /0|one frame, event_count4097, NULL event/output; count precedence|4|
|30|process_events /0|five frames, count4097, NULL event/output; capacity precedence|2|
|31|process_events /0|NULL state, five frames, count4097, NULL event/output; state precedence|1|
|32|process_events /0|one frame/no events, NULL output|3|
|33|process_events /0|one frame/one event, misaligned events and NULL output; event precedence|4|
|34|process_events /0|one frame/one event, event pointer aliases selected state|4|
|35|process_events /0|one frame/one event, output pointer aliases event arena|4|
|36|process_events /0|one frame/no events, output aliases selected state|3|
|37|prepare /0|bytes0, otherwise valid; old prepared bytes preserved|1|
|38|release /0|clear only magic; retain states/params/report|0|
|39|reset /0|released state; no mutation|1|
|40|process_events /0|released state, zero/no events/NULL pointers; no mutation|1|
|41|prepare /0|valid reprepare at96000, capacity4, source defaults/report0|0|
|42|completion_read /0|cleared report0|0|

All rejected rows preserve complete before/after arrays, including late-invalid rows26..28. Event validation precedes output validation and is transactional. A valid zero/no-event request bypasses unused pointer checks but still requires valid state and capacity. Event/output overlap is status4. No status is inferred from a wire parser error.

Per profile:42 requests; requested frames30; successful frames10 (rows10,11,13,14,18,20 contribute4,1,1,2,1,1); finite event records27, excluding4097 sentinels. Operation counts0..9 are `[1,4,2,3,1,6,1,1,3,20]`; status counts0..4 are `[24,6,2,2,8]`. Largest requested count is the rejected5; largest successful request4. All ten operation bits are present, mask1023, and both bank bits mask3.

## Wire, controls and compact evidence

The C072 header remains version/profile1 for all three Programs; source identity is bound externally. Each input record has4180 words and each output record8349. The exact 48-byte check summary is `C072CHK\0` followed by `[1,1,42,4180,8349,30,27,1023,3,5]`. Each input is702264 bytes. Each expected response is1402656 bytes, or350664 words including the six header words; compared record words are350658. Three shared pairs contain6314760 bytes. The two optimization consumers reuse those exact pairs without duplication.

`expected_stream` applies a literal row-indexed effect table to the carried host arrays. It implements only mechanical host copies, guarded-array serialization and compact literal word patches. It contains no opcode-dependent DSP evaluator or report computation from an emitter/model. C072's reader is invoked with the literal stream as its own expected argument solely to validate guards, carry, metadata, extents and serialization. The retained field names `modeled_*` and status `C072_MODELED_RAW_WORDS_MATCH` are not relabeled as native evidence.

Three valid summaries receive `C072_CHECK_SUMMARY_MATCH`. Two malformed INPUT raw files are retained under `offline/fixtures/malformed-inputs`: `late-reserved0.bin` changes request42 field11 at byte685588 from0 to1; `extra-eof.bin` appends00. The first must refuse with wire reason `reserved words` and reader reason `input reserved/FP`; the second with `input exact EOF` and `input count/exact EOF`. Both declare a future parser exit2; no parser process is run here.

One compact OUTPUT control changes Incoming request10 word4212, its first successful audio sample, at absolute byte317436 from positive zero to negative zero. Structural inspection must return `C072_STRUCTURAL_WORDS_INSPECTED`; comparison against the original literal stream must refuse exactly `case 10 word 4212: got 80000000, modeled 00000000`. Retain coordinates, both hashes, extent and actual diagnostic, not a duplicate changed1.4MB response. This proves reader comparison causality only.

## Producer and receipt interface

`construct(profile)` returns a `C093-source-literal-event-fixture-v1` / `C093_SOURCE_LITERAL_EVENT_FIXTURE` dictionary with42 records/labels/literal_effects, layout, tokens, timeline, summary and count vectors. `build(output, inputs_path)` requires the fixed absent output `artifacts/checkpoint-C093-01/offline/fixtures` and fixed admitted input. It authenticates the source freeze, own source, two dependency source identities, canonical source bytes and exact scope before normal imports or creating output. CLI execution additionally requires Windows Python `-I -E -B`. The root's one reviewed offline producer may call build; there is no host/model invocation here.

Freeze fields consumed are `sources` (absolute path to SHA), `cases_sha256`, and the exact AST-readable `wire_control_expectations`. The root wrapper independently authenticates the full source/tool/config closure, reviews, resource policy and inherited closed roots. This fixture module does not replace that outer gate or rescan unrelated historical archives.

For each profile the five files are `input.bin`, `expected.bin`, `fixture.json`, `check-summary.bin`, `wire-inspection.json`. Add the two malformed inputs, `MALFORMED_CHECKS_01.json`, `WORD_CONTROL_01.json`, and `RECEIPT_01.json`:20 successful files,19 entries in the receipt's relative-name SHA artifact map, excluding itself. Failure preserves available partial output and `FAILED_01.json`; no unchanged retry is authorized.

Receipt schema/status are `C093-literal-event-fixtures-v1` / `C093_LITERAL_EVENT_FIXTURES_PASS`. Each `profiles[profile]` has `profile`, bound `input`, `expected`, `fixture`, `check_summary`, `wire_inspection`, counts `calls:42,requested_frames:30,successful_frames:10,finite_event_records:27,response_words:350664`, byte extents and string-keyed status/operation count dictionaries. A binding is `{path:absolute,sha256}`. `malformed_inputs` entries contain `label,input,source_input,input_bytes,expected_parser_exit:2,wire_reason,reader_reason,actual_wire_validation_errors`, plus `patches:[{offset,u32_before,u32_after}]` or `append_hex:'00'`.

Top-level counts are `fixture_profiles:3,records_per_profile:42,expected_requests:126,expected_requested_frames:90,expected_successful_frames:30,expected_event_records:81,expected_response_words:1051992,shared_optimization_consumers:2,valid_summary_checks:3,malformed_wire_checks:2,expected_word_controls:1`. The receipt also binds inputs, freeze SHA, cases SHA, selected dependencies, expected-word-control report, control expectations and artifact hashes.

Authority fields remain `host_executions:0,generated_DSP_executions:0,fresh_model_calls:0,old_campaign_replays:0,runtime_evidence:false,execution_authority:false,source_literal_oracle:true,reader_checks_are_wire_validation_only:true`. This slice prepares six later image consumers and adds zero runtime profiles or complete Legacy18 cells. A later source-reviewed plan, fresh resource/usage gates, actual process provenance and all-word retained-data review are required before any execution credit.
