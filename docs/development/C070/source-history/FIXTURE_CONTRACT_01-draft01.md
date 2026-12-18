# C070 independent Computed host-fixture contract

The new `source-snapshot/c070_computed_event_fixture.py`, SHA256 `575867b288d69631a75cc5849d283ba1cf1641f2b92633a3614faa8aa0fa0f05`, specifies finite raw-u32 expectations for the canonical ComputedBody with the unchanged C058 public host/wire and strict reader. Authorship used file/source/JSON/byte/hash inspection and source writing only. No project import, fixture/model construction, compiler, test, auditor, assembler, linker, host, generated image, or native API was executed by this author. Root alone constructs and checks the reviewed package. All expected-stream records and frame traces are modeled expectations until compared with a separately admitted, authorized actual process.

## Independent source meaning and identity

The canonical source is the existing 237-byte UTF-8/LF `docs/development/C035/fixtures/computed.aud`, SHA256 `ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9`. Its process computes `next=true`, emits positive-zero audio, commits quiet from next, and captures completion `next,on_id,off_id`. The completion root is value3, with token roots1/2 and control parameters0/1. Therefore every accepted positive frame reports `[3,current_on,current_off,0]`, regardless of incoming quiet. IncomingBody's root0 and first false flag1 are different semantics and are not imported as a verdict.

The independent C068 Rust oracle, read only, has SHA256 `1b9fa87fddc8f5f75186c7ba1a46eb9af9c8430911c460e42922dced2200f927`. Its contract derives owner-qualified fingerprint **00bfe2db / 12,575,451** from the canonical name/layout feed, not an observed machine result. C070 reuses that frozen source-derived identity and literal meaning. C066's source supplies only the previously reviewed wire/storage and finite-request construction pattern; no previous fixture, compiler, Plan, emitter, reference, Rust oracle or auditor is imported. The new builder has only hashlib/pathlib/json/struct imports and CLI argparse. It does not copy any observed C069 machine outcome to choose expectations. C070 linked admission separately rechecks the pinned C069 prerequisite; that adds no new numerical coverage and does not determine this fixture's verdict.

The public instance is **44 bytes / 11 words**, with 48 bytes of host interior backing. Header words0..3 are `[41554401,capacity,rate,00bfe2db]`; quiet is word4/byte16, parameters5..6/bytes20/24, and report7..10/bytes28/32/36/40. Backing word11/byte44 stays `a5a5a5a5` and is outside the instance. Descriptor capacity48 is distinct from public-instance size44. Prepare writes the11 public words, completion Info accepts24bytes, and Read accepts16bytes. Reset sets quiet0 and report0 while retaining current parameter words. Release changes only magic, including when a nonzero completion report is present. All successful process calls commit quiet1. Raw floating token words undergo no arithmetic, conversion, finiteness check, or canonicalization.

## Frozen literal timeline and observable distinctions

| Frame | Ordered raw parameter writes | Incoming quiet | Committed quiet | Report | Audio |
|---|---|---|---|---|---|
|0|on80000000, on7f812345, offffc54321|0|1|3,7f812345,ffc54321,0|00000000|
|1|off00000001|1|1|3,7f812345,00000001,0|00000000|
|2|on7fc12345|1|1|3,7fc12345,00000001,0|00000000|
|3|on40000000, offff812345|1|1|3,40000000,ff812345,0|00000000|

Seven event records preserve same-frame list order and apply before capture. The second on write at frame0 wins. The whole four-frame block is compared with rebased partitions `[0,1,0,2,1,0]` and seven ordinary setters before four one-frame process calls. Complete public backing and audio agree, including last successful report across zero partitions. Three further whole blocks start from independently supplied valid/default seeds with caller MXCSR1fa5/7f80/9fc0; baseline mode is1f80. Synthetic frame/import/declared-step metadata describe source dependencies and are not actual instruction traces.

Five raw quiet groups use the following admitted-header seeds. Host `reset_state=1` copies those bytes; it is not DLL reset/prepare creating arbitrary quiet values. Each group performs a zero event call with unused null audio/list, a carried invalid-tail rejection, a carried successful empty-event **one-frame** call, and an independently seeded ordinary **one-frame** call.

| Raw quiet | Raw on/off | Positive first report flags, both APIs |
|---|---|---|
|00000000|3f800000 / 40000000|3|
|00000001|80000000 / 00000000|3|
|00000002|7f800000 / ff800000|3|
|80000000|ffffffff / 7fc12345|3|
|ffffffff|00000001 / 007fffff|3|

The initial poisoned report is `[12345678,87654321,80000000,13579bdf]`. Zero/rejection preserves raw quiet, current parameters, every report word, backing slack and other guarded arrays. Positive calls output exactly one zero, preserve17 unused audio words, commit quiet1 and publish the table's flags/current raw controls/reserved0. Wire after-state words `[95:102]` are `[1,on,off,3,on,off,0]`; audio `[105:123]` is `[0]+17poison`.

These one-frame quiet0 responses make substitution of incoming false root0 observable: wrong flags1 differs from expected3 at response word98. The whole four-frame block alone would hide that first-frame error behind its final flags3. A new **one-frame ordinary process after DLL reset** supplies another explicit false-incoming/computed-true boundary. It follows a cleared-report read, publishes `[3,00000001,007fffff,0]`, and is followed by release, which preserves that nonzero report while clearing magic. To keep exactly64 requests, the redundant read after the complete partition sequence is omitted; the complete partition report/backing comparison remains. `groups` exposes `whole`, `partitions`, `ordinary`, `caller_modes`, `raw_bool`, `reset`, `post_reset`, and `release`.

Nonzero quiet cases are not additional wrong-root falsifiers: Incoming also reports3 from nonzero. Computed public results cannot distinguish missing import normalization or capture after the identical true commit because incoming quiet is unused by root3. C069's separately reviewed raw trace obligations cover those properties. Current-token capture before events and wrong duplicate order are consequential in the declared frame semantics; boundary observations alone do not prove every hidden intermediate capture or transient store occurred in the intended order. Full-list invalid-tail rejection, guard/slack preservation and boundary MXCSR restoration likewise do not independently expose every internal read/write or FP-mode transition.

## Finite requests and source-declared totals

The exact inventory is **64 calls, 62 requested frames, 35 modeled successful frames and50 declared event records excluding the4097 sentinel**. These are source-derived constants checked by the builder when root calls it, not results of running it during authorship. The successful frame sum is whole4 + partitions4 + ordinary4 + three further whole blocks12 + ten raw-Bool one-frame calls10 + post-reset1 =35. Rejected requested frames remain27, giving62. Declared events are whole7 + partitions7 + caller-mode wholes21 + five invalid tails10 + descending2 + bad-index2 + state-list alias1 =50.

| Operation |0 query|1 prepare|2 reset|3 setter|4 process|5 read|6 release|7 info|8 event query|9 event process|
|---|---|---|---|---|---|---|---|---|---|---|
|Calls|1|4|1|8|12|4|1|1|1|31|

Status counts are0:49,1:3,2:1,3:2,4:9. The three status1 calls are null state, ordinary processing after release and reading after release. Setter index2 returns2. Ordinary/event output-state aliases return3. Nine status4 cases are five invalid tails, descending events, invalid final parameter, count4097, and event-list/state alias. Other requests include all ten exports, event-count guard, reset/clear/read/post-reset/release/reprepare lifecycle and empty-event/ordinary equivalence. The finite construction deliberately does not claim a complete public error matrix.

Case IDs are one-based and groups hold zero-based indices. Important IDs are whole5; partitions8..13; ordinary18/20/22/25; raw-Bool event/ordinary positives32/33,36/37,40/41,44/45,48/49; reset58; cleared read59; post-reset process60; release61. Reprepare64 uses capacity1. Maximum positive frame count is4 and stored event count7. Host limits remain64 calls/18 audio slots/eight physically stored events, with4097 allowed only as a count-guard sentinel. No64/4096-frame host or two-instance claim is made.

## Package API and unchanged host compatibility

`construct()` returns `C058-event-fixture-v1` / `C058-wire-v1`, profile0, semantic profile `C070-ComputedBody-raw-u32-computed-true-completion`, exact input/expected records, labels/groups, model traces, layout/source identities and counters. `encode_input(records)` and `expected_stdout(fixture)` return raw bytes. `build(destination:Path)` constructs once and exclusively creates a new directory containing `cases.json`, **`computed-events.bin`**, `expected-stdout.bin` and `expected-check.bin`, returning absolute paths/hashes and explicit counters under `C070-computed-fixture-package-v1`. Existing output paths are never overwritten or removed; partial failures remain inspectable.

The unchanged protocol uses a24-byte header, 87input/164output u32 words per call and guarded STATE14/AUDIO20/EVENTS26/QUERY14 storage. Complete74-word before/after regions are retained for every response. Guards are13579bdf/2468ace0; poison a5a5a5a5. Input is **22,296 bytes**, expected stdout **42,008 bytes**, and check summary **40 bytes**, with check words `[1,0,64,87,164,62,50,1023]` after its magic. Pointer selectors are modeled only through the safe physical regions, null and unaligned interiors supplied by the existing host; no arbitrary address is emitted on the wire. Header validity, carry/reset selection, query workspace, zero/error no-store rules, backing slack, array guards and exact byte extents remain explicit.

| Unchanged reusable input | SHA256 |
|---|---|
|C058 host header|4804d125a63e7925bdf78067615f990fbbecb3826522c6f9af55477e80c97a81|
|C058 host C|7ab1e72128e427470e171950e1ca70ec42a80c29b83a791e0d3cea10d3180417|
|C058 strict reader|c68c65b60743d066ade30c7a71e5e5c769acf6672a7faf4a114d89eb6bbf7063|
|Accepted C058-03 host.exe|7a420ff580146bb7484b53771897dcf158ea6fd02594b46688e0322a476cfa7e|

File inspection found no host/reader incompatibility: both are layout-neutral, retain48 backing bytes, and accept the unchanged wire and finite selectors. Their physical hashes were checked without loading the host. The strict reader compares all expected words and does not import this builder or a compiler. Current source/image/fixture review and exact pinning remain required. Synthetic expected-stream inspection does not establish native execution, numerical machine admission, timing, DAW/listening or full Legacy18 qualification. C070 makes no native process; a later reviewed launcher/plan, no-floor ordinary eligibility, fresh actual reset/time/resource checks, contained process evidence and independent retained-data review remain separate.
