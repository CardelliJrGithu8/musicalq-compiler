# C092 LLVM event linked-image admission

Status: PASS, independently reviewed. Six unchanged canonical LLVM event objects link successfully at O0/O3; all six images and sixty causal image controls pass offline admission. The images bind sixty direct exports, thirty-six runtime entries, seventeen literal fixups and 19,963 complete object-text bytes. No host, DLL loading, generated DSP or old model/test campaign ran. Runtime coverage remains twelve selected profiles and zero complete Legacy18 cells.

[SCOPE_01.md](SCOPE_01.md) and [INPUTS_01.json](INPUTS_01.json) define the exact slice. Intake SHA-256 is `058d33cd3fa7c84662ee456511c45c9b9e045fc807f8e8577b2e62456735b5a3`; parent checkpoint is `3c57b04a05cee96087ce5bf358dab986a21c097d`. All four completed C091 roots remain sealed: 64 files/1,192,780 bytes. Earlier failures and every resource hold remain inherited.

## Source and producing run

The adapter [c092_event_linked_image.py](../../../scripts/c092_event_linked_image.py), SHA-256 `f6408d0d80f4483cf9bc7993cac9b4d7697a3c4d243ed99aecc8f235268e70a1`, reuses pinned C091 pure metadata helpers and adapts existing LLVM PE and metadata-ownership checks. It invokes no old public auditor or interpreter and retargets no old globals. The bounded wrapper [c092_validate.py](../../../scripts/c092_validate.py), SHA-256 `b4551a41905e9795e19e0b32d58624c6691e30c827a9b833bc35add0ba3e1434`, uses C091's named context API and the unchanged C086 Job helper.

[SOURCE_FREEZE_01.json](SOURCE_FREEZE_01.json), SHA-256 `fb3d6bd335a76f396565781438b04c85f7fdf7620c30a2ed61d0955c732e093e`, binds 590 sources and nine tools, preserving all 558 inherited source pins and eight tool pins. The explicitly added LLD binary matches the historical C047 pin `72de1900946337aba56616b14713a2efa293ecdf54b945a9d7d0f6676c3b9ecd`; nothing was installed. The nested C090 selected receipt is explicitly pinned before consumption. The source-only intake-map preparation error and two unexecuted source predecessors remain preserved separately from this successful producing campaign.

Independent contract, runner and adapter reviews precede integrated [source acceptance](SOURCE_REVIEW_01.md), SHA-256 `bbcb50ea0cf6c1b4f477cc2145a63c2983ffb751bf38fc14da5c832059b0229d`. The fixed [link plan](../../../artifacts/development-C092/LINK_PLAN_01.json), SHA-256 `0a2de1b63bc1b60135f0c78b648db88814f55e3c62a2582b07c6d9e34c5e5161`, supplies six exact argv rows, eighteen unique output paths and an explicit minimal environment. Six bounded LLD jobs precede one bounded offline admission child. No compiler/object re-emission or host rebuild occurred.

## Admitted images

| Role | DLL bytes | Whole object text | Direct exports | Runtime entries | Literal fixups |
|---|---:|---:|---:|---:|---:|
| Incoming O0 | 6,656 | 4,359 | 10 | 10 | 0 |
| Incoming O3 | 4,608 | 2,177 | 10 | 2 | 6 |
| Computed O0 | 6,656 | 4,303 | 10 | 10 | 0 |
| Computed O3 | 4,608 | 2,420 | 10 | 2 | 6 |
| Latched O0 | 6,656 | 4,506 | 10 | 10 | 0 |
| Latched O3 | 4,608 | 2,198 | 10 | 2 | 5 |
| Total | 33,792 | 19,963 | 60 | 36 | 17 |

Each positive report binds its image/object/listing/canonical source and exact retained C089/C090/C091 qualification. Raw linked text matches every original object byte after replacing only the seventeen actual REL32 fields. Every direct export starts at its exact COFF symbol. Complete runtime ranges and handler-free unwind bytes match object metadata, including O0's ten entries and O3's legitimate leaf absence. Literal payloads have exact bytes, RO/NX backing and correctly aligned virtual targets.

All unowned metadata bytes are zero, file-alignment executable padding is inert, and no entry/import/TLS/extra loader directory, executable section or overlay is present. No actual unwind-range coalescence occurs in these images. Exact same-kind sharing is source-reviewed policy whose sharing path was not exercised here; this run does not qualify arbitrary images or future toolchain output.

Nine controls run per image: changed query code, aliased query-events export, forwarded process-events export, changed runtime end, changed event-unwind allocation, writable text, import directory, executable padding and overlay. Each O3 image adds a misaligned REL32 literal target and changed literal payload. All sixty raw changed DLLs refuse at their frozen typed stage/reason; missing prerequisites or construction errors earn no intended-control credit. Changed images, diagnostics and the aggregate control table remain retained.

## Gates, artifacts and independent review

All seven jobs exit zero with verified cleanup, zero active processes at primary exit and no timeout, overflow, capture or handle-close error. Peak committed memory across the individual Jobs is 152,600,576 bytes; each records two total processes. All linker streams are empty; the offline child emits 99 stdout bytes and no stderr. Diagnostic child durations are not compiler-performance measurements. Limits remain 180 seconds per child, 2 MiB combined stdio, 4 GiB aggregate Job memory and sixteen processes; no aggregate seven-job deadline is claimed.

Fresh actual usage/reset/time checks pass with launch ages 32/42/53/63/73/82/90 seconds and final age 99 seconds, reset `1793293898` and no remaining-percentage floor. Final checks preserve 590 source pins, nine tools and the complete C091 seal. Free C is 109,961,916,416 bytes against required 97,563,285,437; free D 993,390,530,560 against 4 GiB; available physical RAM 44,773,896,192 against 8 GiB. Output/temp and Git-growth caps pass, temporary storage is empty and all inherited holds remain. These are polled observations rather than filesystem quotas.

The [child receipt](../../../artifacts/checkpoint-C092-01/admission/RECEIPT_01.json), SHA-256 `2e06156e1668eb8094040b8b271480349435c2d239127cb28d028aea8140d64d`, binds 127 artifacts/442,031 bytes before its own receipt; its complete tree has 128 files/458,989 bytes. The [outer receipt](../../../artifacts/checkpoint-C092-01/RECEIPT_01.json), SHA-256 `a2ef91cbbbecb283aaea82fb0290fa3d5c4747c8a6b7bdbac9da61bde8d22ee8`, binds 174 artifacts/934,789 bytes; its complete tree has 175 files/956,965 bytes. Root's separate artifact check retains exact per-role image/report hashes and all seven command summaries.

Independent [actual-data acceptance](ACTUAL_REVIEW_01.md), SHA-256 `67c56315f6c152c11bff30dae18db46d46c23025ecd86c6f6ea6a0105563dd6f`, corroborates both maps, all six proof joins, raw relocated text/export/runtime/literal ownership, sixty actual mutation causes and every command/final gate without replaying project functions or models. Local checkpoint/post-commit checks remain separate from the producing campaign.

## Next

C093 should bind the retained C072 full-event host, prepare three independently source-derived fixture pairs shared across O0/O3, and admit a matching six-image execution plan using existing transport/reader APIs. Keep four-frame/seven-event/two-bank limits explicit; old transport-only modeled outputs are not canonical DSP expectations. Parser admission and subsequent bounded native execution retain separate source/image/host/plan and fresh usage/resource gates. No new host, compiler build, interpreter or completed test replay is needed. General alias safety, full public-module authority and native-runner/runtime authority remain false in C092.
