# C087 actual campaign review 01

Status: C087_ACTUAL_FAILURE_REVIEWED

Verdict: the actual campaign failed. Zero positive profiles, zero object/listing controls and zero primitives completed. No C087 structural qualification, semantic-machine admission, image admission or DSP execution credit is established. Earlier source acceptance remains historical source review, not a passing campaign verdict.

This independent retained-data review used plain JSON, byte hashes, exact current artifact names, retained raw listing/source reads and static address arithmetic only. No project import/function, auditor/decoder, test, model, compiler/disassembler, Git or native replay occurred. All frozen C086/C087 sources and prior evidence remain unchanged.

## Actual failure and command evidence

Root session 88614 terminated with exit 1 (completion chunk 5fd057). Its `ROOT_EXIT_01.json` is SHA-256 `b2fb5d5b0654b3cb5032f62ac0de7aca8e6100dae65c6905b3b2e89062356065`.

A87 contains exactly the following five retained files, 34,746 logical bytes in total:

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| audit/FAILED_01.json | 347 | 60b4122911c17c475102c3ad13938c7a2f1865aa27c2b86bfa7a15540d7294cc |
| audit-command.invocation.json | 19510 | 50a57ada24e7367ea689525ba0a228ba4d0d7f140dfc7b55affcb770db4a54ff |
| audit-command.result.json | 12560 | 2e2cceb6cf206850660001f66a14a9f8f704f21027219e3c164876d5ea761893 |
| audit-command.stderr | 2329 | 87f21b18d6eecd19c0c5f0d1cc60516945b711945713f3205744e2604585d01d |
| audit-command.stdout | 0 | e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 |

No receipt, completed positive report, object/listing control artifact, or primitive artifact exists. There is therefore no successful receipt artifact-map verdict to review.

The invocation names the pinned isolated Python executable with `-I -E -B`, the reviewed C087 auditor, the exact C087 input manifest and exclusive A87/audit output. This is one commanded auditor invocation, with two total Job processes reported; no compiler/linker/disassembler or generated DSP command was invoked. Actual primary exit was 1 after 0.640147700032685 seconds. Cleanup was verified, handle-close errors were empty, no timeout or stdio overflow occurred, and the Job had zero active processes at primary exit. Peak committed Job memory was 19,988,480 bytes. Captured stderr is the typed alias-refusal traceback, not a cleanup or resource failure.

The diagnostic identifies `aud_process_events`, PC 4037 / text offset 0xfc5, stage `stack_alias`, reason `no partial pointer spill clobber`. It arises while analyzing the first Incoming O0 object. This does not mean a partial-width machine store occurred.

## Exact static cause and policy boundary

The retained raw Incoming O0 object is unchanged SHA-256 `de928dda24f7c835c0639ca1650c984e49d85cc9d7a9f0ef80084eff82a4dfdb`. At text offset 0xfc5 the actual bytes are `48 89 4c 24 18`: a whole eight-byte MOV to `[rsp+0x18]` from RCX. At 0xfb9, LEA forms RCX from `[rsp+0xf0]`; the ADD at 0xfc1 adds 0x18. With the certified body depth of 312, the new pointer is entry-relative -48, and the destination begins at entry-relative -288. Both lie in the already checked live allocation.

The traceback points to C087 `store()` line 188. Before writing the new tags, that predicate requires any preexisting tags over the target bytes to be one coherent complete eight-byte spill. This constrains the overwritten value even though the machine instruction overwrites the entire target without reading it. Ambiguous tags introduced by a loop merge or reused overlapping slots can violate that obsolete-shape requirement. The actual diagnostic does not retain the old tag values, so this review does not claim which specific old fragment or merge state was present. It establishes the full-width instruction and the inappropriate old-shape prerequisite directly from retained bytes and source.

A prospective correction must keep address/width/local-bounds checks and reject a newly stored tracked pointer unless its value and full eight-byte destination are valid. For an admitted write, it can replace exactly the written byte tags independently of the overwritten tags, leaving every untouched tag or ambiguous fragment intact. This is write transfer, not permission to make torn pointers untracked. Existing reload checks must still reject any tagged load unless it is a complete eight-byte, unambiguous, contiguous spill with matching provenance. A partial overwrite followed by a full pointer reload must therefore remain a refusal; a complete overwrite must replace the full prior value. Partial GP register rules, external escape restrictions and conditional/read-modify-write source checks must remain unchanged. Any successor needs its own preserved-source review and discriminating primitive outcomes before producing work; this review authorizes no repair or retry by itself.

## Final gates and preservation

`VALIDATE_POSTCHECK_01.json` is SHA-256 `5e71d8b80d7bc6c10d732ecc15cef4863fd8685691ef83f39f7dc4a70b3b9aca`. It retains the command action error and an empty independent final-error array. Its source check reports all 343 current sources, the exact freeze `f9a629bc299e06cac114b5544dcfed9840c307288a59e66d39be0af2535700bb`, and the closed C086 seal of 34 files/592,391 bytes intact, with the earlier C085/C084/C083 preservation chain intact. Current operational source hashes independently remain equal to the frozen identities.

Ordinary usage was allowed with reset 1793293898, no percentage floor, age 52 seconds immediately before launch and age 61 at the final gate. Resource errors were empty. The final observation records new output 244,921 bytes and empty T87 under their separate 64 MiB caps; free C 117,443,780,608 bytes exceeds the unchanged required 96,892,196,797, free D is 1,006,507,511,808, and available physical memory 37,765,206,016 exceeds 8 GiB. These final observations are retained historical measurements, not a new live capacity gate.

`VALIDATE_FAILED_01.json`, SHA-256 `881b93eaf77a67bd5337702c203df0451a3dddcd2a642452e1809329bc063b38`, correctly preserves the failure, empty postcheck errors, zero generated-DSP executions and `unchanged_retry_authorized: false`. Source, permission, resource and cleanup success do not convert the auditor rejection into a positive structural result. C086 remains failed and sealed; C087 is retained as this additional failed attempt.
