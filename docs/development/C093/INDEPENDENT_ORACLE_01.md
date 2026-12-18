# C093 independent canonical event oracle

Status: C093_INDEPENDENT_ORACLE_SOURCE_READY

These are source-derived finite expectations for a prospective literal C072-wire fixture. No fixture builder, compiler, interpreter, model, host, DLL or DSP was executed to derive them. No numerical result or execution authority follows. The independent fixture author must bind the exact raw inputs,42-row inventory and expected words before producing; this document is not a second evaluator.

## Source authority

| Source | SHA-256 |
|---|---|
| C035/fixtures/incoming.aud | 722a952b144955e03674f86b0619d26c5fe32eb0f294a98c7fc682982e5ce980 |
| C035/fixtures/computed.aud | ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9 |
| C035/fixtures/latched.aud | d52c6dc166a1e21411d39b0b9dfdb1b22155059cd570e74d34aee712fdd5b411 |
| src/public.rs | a20402d734c0e4f49c8c02ce2659407d6db37d0dc6e817ce9659499f9f379782 |
| src/public_events.rs | 244f74fe7c83102f465c3add2083fc734fb3fe91002e5955952c1a1fa7296316 |
| src/llvm.rs | c18951d98669efdfbdebe063be6a72e0aef4bcd0c56d8bbc5e1ec118b9a9d324 |
| src/completion_queries.rs | 775fed0b26dd76f495dff8ace1e96ac3a84203f8be73f27451f2d7a220be442c |
| tests/native/c072_public_host.c | e1677a50715533b7acb0dee5f9653e1751696c95551bc38674f837c4c5bd029d |
| tests/native/c072_public_host.h | 13109a9aa78bbb12055eb16bd408dec32585a71577bfc27de1f47ac6e06257eb |
| scripts/c072_public_cases.py | 2aefff314a13bb70bf8a393033f47b4aee54118d2475378166e2e4006b45e1d0 |
| scripts/c072_public_reader.py | 177fdfe482e4e4fd1a9bd4736d2437e3f2de86c061cfe34af0a16a1d24c03a28 |

Canonical files are under docs/development. The maintained emitter and certified public layouts supply ABI mechanics; the three canonical Programs supply the semantic expectations. No prior model's produced words are an oracle here.

## Public words and lifecycle

All prepared headers are `[0x41554401, capacity, rate_bits, fingerprint]`. For the proposed finite matrix capacity is4 and rate_bits0x473b8000 (48kHz). Prepare accepts capacity1..4096, finite positive raw rate between the encodings of8000 and192000 inclusive, adequate byte count and valid aligned state placement.

| Profile | Public bytes | Ordinary state bytes | Parameters | Report | Fingerprint |
|---|---:|---|---|---|---:|
| Incoming | 44 | quiet at16 |20,24 |28,32,36,40 |12439219 |
| Computed |44 |quiet at16 |20,24 |28,32,36,40 |12575451 |
| Latched |48 |acknowledged on/off at16,20 |24,28 |32,36,40,44 |13207594 |

Prepare writes the four header words, zero ordinary states, source default parameters and zero report. Incoming/Computed defaults are0x3f800000/0x40000000; Latched defaults0/0. Backing slack at+44 in the44-byte profiles is outside the public object and must remain unchanged. All48 backing bytes and both guards remain visible to the host.

`aud_reset` validates the prepared header, zeroes ordinary states and all four report words, and preserves current parameters and header. It does not restore parameter defaults. `aud_release` validates the same header then writes only magic=0; it preserves old state/parameters/report/capacity/rate/fingerprint. A subsequent reset/release/process/read through that released valid pointer returns unprepared status1 without erasing those bytes. Reprepare restores source defaults/states/report0, preserving slack/guards and peer bank.

Set-param accepts indices0/1 and transports the supplied32 raw bits; invalid index returns2 after state validation. A setter changes only its selected parameter, never ordinary state or an already stored completion report.

## Completion and event endpoints

A nonempty ordinary or event body writes positive-zero audio words (`0x00000000`) and captures report `[flags,on_bits,off_bits,0]`, where flags=`1 | (Bool(complete)<<1)`. Capture uses the already computed frame roots before deferred state commits. Public state/report are published at successful request completion; an external read returns the final stored frame only.

| Profile | First frame from zero initial states and parameter pairP | State after first frame |
|---|---|---|
| Incoming |`[1,P0,P1,0]` because prior quiet is false |quiet=1 |
| Computed |`[3,P0,P1,0]` because root next is true |quiet=1 |
| Latched |`[3,0,0,0]` because prior acknowledged values are zero |acknowledged=P |

Incoming uses raw Bool normalization: zero means false and every nonzero quiet word means true; it then commits canonical quiet1. Computed's completion root is true regardless of incoming quiet. For constant parameter pairX, Latched's first frame reports the incoming acknowledged pair, commitsX, and later frames reportX. Parameters and acknowledged states are raw F32 transport words; they are not numerically compared or NaN-canonicalized by this source oracle.

For pairsP,Q,R fixed as literal input words by the case contract, use seven events `(offset,index,payload)`:

`(0,0,D), (0,0,P0), (0,1,P1), (1,0,Q0), (1,1,Q1), (3,0,R0), (3,1,R1)`, with D distinct fromP0.

Duplicate offsets and repeated parameter indices are legal. Apply them in list order before that frame: frame parameters areP,Q,Q,R, and D is overwritten before frame0. From reset ordinary state, Incoming captures flags1,3,3,3 with tokensP,Q,Q,R; Computed flags3 throughout with those tokens. Latched captures `[3,0,0,0]`, `[3,P0,P1,0]`, `[3,Q0,Q1,0]`, `[3,Q0,Q1,0]`. Both final parameter and acknowledged pairs areR, but Latched's final public report isQ, notR.

A whole4 request and a rebased1/0/1/2 sequence use the same timeline: first chunk has the three offset-zero events; zero chunk has no events; next one-frame chunk hasQ at offset0; final two-frame chunk hasR at offset1. Their final public state/report and concatenated four audio words agree. The zero chunk preserves the preceding report. Compare the two banks' public semantic fields while independently retaining any intentionally different slack/decoy words.

Valid event offsets satisfy `offset < frames`, order is nondecreasing and each index<2. Offset equal to the request length is invalid4; it is not a post-block or next-block event. A late invalid offset, descending offset or index2 must refuse the entire transaction: no earlier valid parameter writes, ordinary-state commits, report publication or audio stores are permitted. Do not silently clip, sort or partially apply events.

## Status and no-write expectations

For process-events the first applicable gate wins:

1. State placement/prepared header:1.
2. Requested frames exceed prepared capacity:2.
3. Count>4096, nonempty zero-frame list, invalid event placement/overlap or failed full offset/order/index preflight:4.
4. Nonempty processing output placement/extent/state overlap:3.
5. Success:0.

Thus state-invalid+badframes+badevents+badoutput returns1; goodstate+badframes+badevents+badoutput returns2; validframes+late-invalid events+NULLoutput returns4; valid events+NULLoutput returns3. Event/output overlap is an event-placement4, not output3. Ordinary process uses state1, frame2, output3, success0. Every rejected call preserves complete external arrays.

Zero frames with count0 returns0 after state/frame/count validation and ignores unused event/output/input pointers. It preserves report, ordinary state, parameters, audio and other arrays. Zero frames with count1 returns4. With positive frames and count0, events pointer is unused but output validation still applies. All canonical Programs are input-free; input is not an audio oracle or required source buffer.

| API | Valid write/size | Refusal distinctions |
|---|---|---|
| aud_query |bytes>=48; twelve words `[1,48,state_bytes,4,2,0,1,4096,0,0,8000,192000]` |short or invalid placement1 |
| aud_query_events |bytes>=20; five words `[1,20,12,4,4096]` |short or invalid placement1 |
| aud_completion_info_v1 |EXACT24; `[1,16,1,0,1,0]` |wrong size1; invalid output placement3 |
| aud_completion_read_v1 |EXACT16; four stored report words |wrong size1 first; state placement3; valid-pointer unprepared header1; output placement/state overlap3 |

Query/read writes preserve untouched output tails, selected state and peer state. Completion read does not recompute its report from current parameters or current ordinary state. Released-state read returns1 and leaves its old report memory intact. Info/read sizes are exact rather than minimums; do not borrow query/query-events minimum-size semantics.

## Host carry, wire and modes

C072 wire header profile remains1 for all three semantic Programs; the external manifest binds the profile/source identity. Input records are4180 u32 words, output8349, with before/after snapshots and no pointer fields. Host prepare maps arg0=bytes,arg1=capacity,arg2=rate bits; setter maps arg1=index,arg2=value bits and requires arg0=0. Process frames are arg0; event_count is a separate field. Parser constraints and DSP statuses are different layers: malformed unused fields must fail parser admission rather than be credited as DSP refusal.

The host initializes both banks as poisoned backing with guards. Before every request it copies audio/events/query from that row. It copies all14 words of ONLY the selected state bank if reset_state=1, before taking the before-snapshot; otherwise selected and peer state carry from the previous request. Peer state-array payloads and selected-unreset payloads are decoys. First use of each bank requires reset_state1, including a query that has no state argument. Guard-preserving host copy is not a DSP state mutation.

Use reset_state0 for actual aud_reset/release/reprepare/lifecycle/refusal observations so fixture reset cannot manufacture their effects. After a legitimate prepare of one bank, the other bank and its report/slack must remain unchanged. The host body covers48 state bytes,4096 audio words,96 event bytes (eight triples) and48 query bytes, each with guards. Seven-event payloads fit; do not copy the interpreter's128-byte event arena into the wire layout.

Allowed caller MXCSR words are0x1f80,0x1fa5,0x7f80,0x9fc0. Before/after values must match the selected full caller word on every API, including query/lifecycle/zero/refusal. These tokens include distinct sticky/rounding/FTZ/DAZ fields. Internal body mode/order is a separately checked source/model fact; host snapshots do not establish private phase counts, transient capture/commit order, hidden peer reads or same-value stores. Do not infer general alias safety, concurrency or arithmetic exceptional-value behavior from raw-token transport and unchanged endpoints.

## Planned finite inventory and limits

Root's accepted prospective count is42 requests per semantic profile,30 requested frames,10 successful frames and27 declared event records. Proposed op0..9 counts are `[1,4,2,3,1,6,1,1,3,20]`; status0..4 counts `[24,6,2,2,8]`. Both vectors sum42. Maximum successful request is4 frames; an intended rejected5-frame request checks capacity precedence. Whole4 versus mixed1/0/1/2, first-root probe, two banks, all10 APIs, lifecycle and error precedence fit that boundary. Final case-contract/source review must independently confirm exact row mapping and totals before any producing campaign.

Three independently serialized literal pairs may be shared unchanged by O0/O3 because their expected Program/ABI effects agree. At42 rows, each input is702,264 bytes and expected stdout1,402,656 bytes. Three shared pairs plus six future actual stdout streams total14,730,696 bytes before stderr/native metadata. This is a storage forecast, not an adopted resource gate or authority to execute a child.

C093 oracle preparation adds zero model/DSP calls and no runtime profiles. Future parser/plan/DSP admission must retain exact host/image/input/expected identities, fresh usage/resources and bounded cleanup. C072 synthetic transport-only modeled outputs are not valid canonical expectations. The present source-derived formulas will be checked against the independently authored fixture source and its retained literal bytes; no failed observation may be repaired by changing an oracle after capture.
