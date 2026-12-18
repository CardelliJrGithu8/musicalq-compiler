# C095 actual failure and normalization classification

Status: C095_ACTUAL_FAILURE_REVIEWED

The campaign failed because the new witness incorrectly requires all `normalization_events` to be absent on rejection. The unchanged VM records every SETcc instruction in that array, including legal pointer/header/event validation predicates. This is a false witness refusal, not evidence of a production, decoder or interpreter defect. The failed C095 campaign remains failed; no complete positive role or intended changed-object control passed.

## Exact retained evidence

| Record | Bytes | SHA-256 |
|---|---:|---|
| SOURCE_FREEZE_01.json | 207566 | 579cb3118ba323790078aacaaaff671ac2fd32d7a501a15bc589459c79fe5228 |
| A95/semantics/FAILURE_WORK_01.json | 1419 | 72bc797eba9aa15ed21994ea78ed3963be62f637dc97c7a4c821648b975f0d87 |
| A95/semantics/FAILED_01.json | 527925 | 15539c51db2ddea65797c75648aa3b8e35aedbc231be69692e86865666c92a9a |
| A95/semantics-command.result.json | 42058 | 0d9a51acdcf2ac06570677fbb5d17ceccfe5d50cdff3a4c1f3b09f3284ea76a6 |
| H95/MODEL_CHILD_POSTCHECK_01.json | 54837 | 89b0165036ed06bfa3521bb04f73aef4597aaccb404ea249db90e463747c9a98 |
| H95/VALIDATE_POSTCHECK_01.json | 55555 | 6d0c86c54484eba162824af7e7f1a0187fcda72852b660828c7daaf4d264de6e |
| H95/ROOT_EXIT_01.json | 627 | 8954f576d182ff058add86b45ebda2278223d6ec01c927df7b2daf2dbdde7f20 |

A95/H95 denote `artifacts/checkpoint-C095-01` and `artifacts/development-C095`. These physical identities were independently hashed. The frozen witness is `d74ef620ba2cd232ef4de36336a283e6c012cce0858d9ecd1a6290b5f3b2174c`; unchanged C090 engine is `d03827bcd118f720b3a53b688840c61bb36e704840b1c8fef2dd9c2da0b114fe`. The original sources, acceptance, contracts and adverse data are not changed by this review.

## What actually executed

Only Incoming O0 began. Actual returned calls were event64 status0/2,556 instructions, event63 status0/2,530 instructions and late-index64 status4/326 instructions. Exact physical consumption is three calls/5,412 instructions; the first two calls account for 127 successful frames and 5,086 instructions. The third call returned normally from the VM and then failed the witness at its line219 normalization-array predicate. The capacity65 case, five other original roles and all twelve intended semantic probes were not reached. Complete positive-role and control inventories are both zero. First-two-case reuse requires separate per-case retained-data acceptance; a successful prefix is not an accepted full C095 role.

The child exited1 after 16.947585 seconds, stdout0/stderr691 bytes, without timeout/stdio overflow/capture error. Cleanup is verified, with no cleanup or handle-close errors. Child and outer postchecks record 968-source/nine-tool preservation and empty resource/final-check error arrays, while retaining the actual action failure. Ordinary usage remained allowed with reset1793293898, null percentage floor and recorded final ages35/45 seconds. These passed postchecks do not turn the failed action into a pass. No host or generated DSP ran.

## Raw/source diagnosis

The third actual call contains 42 SETcc observations at 24 unique PCs, all before body entry. There is no mode event. The first predicate at text0xaa6 is `sete al` after pointer alignment arithmetic;0xab0 is the minimum-pointer comparison. At0xb06/0xb0f, SETE materializes magic/fingerprint validation results. At0xcfc/0xd02/0xd08, SETB/SETAE materialize event offset bound/order and index<2 predicates. The final invalid index2 makes the0xd08 predicate false and returns status4. The retained raw bytes/listing, source validation logic and actual operands establish their purpose; their legitimacy is not inferred merely from appearing in this failed trace.

In the same original Incoming O0 function, source quiet normalization is a different dependency: text0x1011 loads private ordinary quiet from `[rsp+0xf0]`,0x1019 compares that word with zero and0x101d is `setne r8b`. The failed rejection never executes0x101d. The first two successful calls do execute that source-state-dependent body path. SETcc as an instruction family therefore cannot be equated with source quiet normalization, and a blanket mnemonic or empty-array rule is invalid.

The late-index call's existing status, external-byte/write, private body-write and FP predicates passed before the new array test. Its public reads are header fields at S+0/4/8/12 rather than ordinary source state. No observed source-state/body-field write or FP setup establishes forbidden DSP work in this rejected call. Validation registers and legal private validation temporaries are allowed to compute predicates.

## Correction to the earlier review

My previous compatibility check used `case.get('normalization_events', [])` on old C090 witness case JSON. Those case objects do not serialize that field: the keys are absent, not explicitly empty arrays. Treating an absent field as an empty observation was my review error. The statement in WITNESS_SOURCE_REVIEW_01.md claiming old explicit empty normalization arrays is unsupported and is corrected by this additive record. Root also endorsed the blanket condition during source review. Both historical reviews and the frozen implementation remain preserved rather than silently rewritten. Source acceptance was not actual qualification, and this actual failure supersedes that incorrect inference.

## Narrow successor proposal

A new C096 witness should retain all SETcc telemetry and reject source-observable body access/effects on rejection, without changing the VM, dropping adverse events or adopting a PC/mnemonic whitelist from observed outcomes. Source-state fields are public S+16 for4 bytes on I/C and8 bytes on Latched. Independently certified private persistent-state/report intervals are the role's context+0 for4/8 bytes and context+32/+40 for16 bytes. Reject any read or write overlap of those source-body fields, retain the existing private saved/work-FP/body-capture/commit write and mode checks, retain transactional external-image/write and payload preflight checks, and preserve caller restoration. Header/event validation predicates remain legal.

Those intervals must be derived for every role from canonical public layout and the existing source-bound physical context certificate, before producing. Pointer/header/event predicates may use any correct compiled SETcc form. Do not claim absence of arbitrary pure register calculations: constant/register work has no automatically observable DSP meaning merely because the VM hook is named normalization. Keep unrelated status, ownership, payload, commit, audio and control-discriminator guards intact. This restores a source-derived observable contract rather than relaxing it to match a mnemonic list or failed trace.

Future accounting must seed all three calls/5,412 instructions, including the failed third witness case. If the first two cases earn independent retained acceptance, only the two remaining Incoming O0 cases, five complete roles and twelve new probes need run:34 fresh calls. Two retained qualifying cases plus34 new ones give36 qualifying requests, while the actual physical ledger totals37 calls including this uncredited failed third call. The capacity65 and repaired late-index cases are fresh work; no completed prefix or old model campaign should be replayed. These are prospective counts, not permission to execute a successor.

Review method: ordinary raw JSON/source/listing reads, physical hashes and small independent data parsers only. No project function, witness/VM, test, model, compiler/disassembler/linker, host/DSP, Git or campaign was run. No frozen C095 or closed C094 evidence was edited.
