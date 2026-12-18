# C093 independent actual literal fixture data review

Status: C093_ACTUAL_CASE_DATA_ACCEPTED

Findings: none. The changed recovery campaign produced the accepted finite literal fixture bytes and completed its recorded final gates. This acceptance concerns source-derived expected data, serialization, wire controls and retained provenance. It adds zero host/DSP executions, model calls, runtime profiles or Legacy18 cells and grants no native-plan execution authority.

## Exact actual receipt and authority bindings

Paths below use H93=artifacts/development-C093, PD93=docs/development/C093, A93=artifacts/checkpoint-C093-01 and F93=A93/offline/fixtures.

| Artifact | Bytes | SHA-256 |
|---|---:|---|
| A93/RECEIPT_02.json |5968|59a26d009391db5fa95203be492aaed344f6119836312b4f0aee04c16a69f100|
| A93/offline/RECEIPT_01.json |4162|7b6764fb9733ed95fe909407586330e8379cdf366915297474e3aef46884764e|
| F93/RECEIPT_01.json |12228|cd6ed2dfbec76ff610c23c2c2bbe0068a2a4ea76c91cebc849f5cb7ee7922cef|
| PD93/SOURCE_FREEZE_01.json |139115|dc6fe2d877662b6261af1ce81bb7dc458ed6cc6af2b625038f9b29738fe95047|
| PD93/recovery-02/SOURCE_FREEZE_02.json |140941|9c48b7571ee142303d89960a89bb0d6d14aa26ff3521ea6d3f041e820767bbbb|
| H93/recovery-02/VALIDATE_POSTCHECK_02.json |39700|f90a1fec4023104488d28ce90d10ca540cdd0a54f1109ed16b5f3a4a99aa1e09|
| A93/offline-command-02.result.json |31183|5fb658b2337fef059676842b82859873a764c2f3a8d9ce3696748cb8bb2ce319|
| A93/offline-command-02.invocation.json |39177|7c44b8542b663741e93b6a6c5533bf5bd05fb0bdbca70bfa133ea185e9411bd3|

The fixture source remains ac7dbbf1c522d83f5e0715689367154146b91bf8ecb49784cbdf73d1cfcb720d, CASE_CONTRACT bacd90e38060700b6d2d86299796decb1004ad5d94429ffcb4ea6d4f0770eccc, independent oracle32c3ffd9ad795e63ef2d96b42d74de3082d0b91b9d218f3b3fe69769f4d5797c and independent source review62a928d9c0947e549b2a7eedb1630899f2cdd9879370a383ed04d77a838878a4. Both freezes preserve these exact source identities. The original child producer and fixture receipt correctly name freeze01; the recovery outer receipt and final source check name freeze02. These are deliberate distinct authority layers, not substituted identities.

The reviewer authored the independent source oracle and reviewed the separate fixture source. The reviewer did not author the fixture/expected serializer, C072 wire/reader/host or recovery runner. Review used stdlib JSON/struct/hash/AST/path checks over retained bytes only. No project module or function, producer, reader, interpreter, model, compiler, linker, host, DLL, generated DSP or Git command was invoked.

## Full raw-word and literal-effect checks

Each physical input has702264 bytes (175566 words including its header); each expected response has1402656 bytes (350664 words including header). The three input/expected pairs total6314760 bytes. Exact input/output identities, six header words, all14/17 prefix words, all before/after array words and exact EOF were checked independently. This covers526698 input words and1051992 expected-response words, of which1051974 are response record words.

| Profile | Input SHA-256 | Expected response SHA-256 |
|---|---|---|
| Incoming |4c877f139e8c588944987e055ecd0137d3ca53339e0a2522aa76ac9ca1dc2468|d09399db69caa1904153610989173c6a85250e339383fda020f7a8eaf039d75b|
| Computed |4c877f139e8c588944987e055ecd0137d3ca53339e0a2522aa76ac9ca1dc2468|302da755aae6686bde158dd05b05c7460851814be3b1b0467e73e96780ae4318|
| Latched |ced0b5d6d226fd0349959161c681b5f1f4425d7912640e60408a3f9a5d3b1d85|a733556d3092ab7164efdd1ed0517cb1f66cee3b26f01d13468ecdfe6a7f39fd|

The compact fixture JSON identities are Incoming9c34c7dc7609a448dd5629525ec3f0592dda94b9966c2b18a02bd482921556f9, Computed946f736e5dc051956e092579fbee1530ad65bd8452ff6a73bd35ffd9f1da6b9b and Latched6b382df7488875290145f2d9c6a3482b62beb5d715c1ee9937693fe09c1d5dea. Their profile/source/layout/tokens/labels and literal effect tables agree with the reviewed source. Identical I/C input bytes are expected: their profile identity and prepared-header fingerprint differ in source authority and expected effects, not the C072 wire profile field.

Independent comparison used the already reviewed fixed42-row metadata/event inventory, independently written literal row patches and mechanical C072 copies. It did not evaluate DSP opcodes or recompute behavior with an interpreter. Every row's compact input patches were expanded and matched to physical input bytes. Every declared effect was compared with the independent literal effect table, then applied only as mechanical byte/word patches to the carried workspace and matched against every retained response word. State banks copy only on first-use rows1/2 with reset_state1, peer banks carry, and audio/events/query reload on every row. Guards,44-byte public slack, decoys, untouched tails and complete rejection/zero snapshots all agree.

Per profile, all42 rows match30 requested frames,10 successful frames,27 finite event records, op0..9 vector[1,4,2,3,1,6,1,1,3,20] and status0..4 vector[24,6,2,2,8]. The three48-byte summaries are identical SHA7d16db8731b26a7831050a077fd12c61b6a68a3833b2667cd2260544ee2436f8 and contain[1,1,42,4180,8349,30,27,1023,3,5]. Across three literal profiles this is126 prospective requests,90 requested frames,30 successful frames and81 event records. These are expected fixture contents, not actual generated-code call counts.

Direct endpoint checks confirm whole4 bank0 and mixed1/0/1/2 bank1 used public words agree. Incoming first-root report is[1,7f812345,ffc54321,0]; Computed is[3,7f812345,ffc54321,0]; Latched is[3,0,0,0]. Final I/C report is[3,7fc0beef,ff800000,0]. Latched final report is[3,80000000,00000001,0] while acknowledged/current parameters are R=[7fc0beef,ff800000]. Ordinary carry then reports P; setters to S leave that stored report intact. Zero/late-invalid requests preserve state/report and all arrays; reset retains parameters, release clears only magic, released operations refuse, and96kHz reprepare restores defaults/report0. All caller MXCSR words and full before/after echoes match the frozen cycle. No private phase trace or hidden-access inference is made from these snapshots.

## Actual malformed and comparison controls

MALFORMED_CHECKS_01.json is1907 bytes/SHA8a52ad7fe716086b8d1a60e901ec7643137830beba879fa6b338cf3a27494ecd. The late-reserved file is exactly the incoming input except record42 field11 at byte685588 changes0 to1; its SHA is ef03a8363ea7123f8a7cc281f80e9e04e0d5b81f7de2b84c3f9fd96eecc769b3. The extra-EOF file is exactly the input plus00, length702265/SHAde00d35e6a37b57e76cd7e557d2d1a5886e84149fc80d0e042b08cf2e2451332. Recorded wire/reader diagnostics match the frozen reserved and exact-EOF reasons respectively. Parser exit2 remains a declared future process expectation; no parse-only host process ran in this campaign.

WORD_CONTROL_01.json is739 bytes/SHAbbd7c09cac6dbcb731a66570014bc806d9d0dd624a2b799618d40012a59af8e6. Reconstructing its single recorded patch in memory yields changed SHA6579aaeb997d12d693063e75d5adac5e4df8352e491b45161a563cce2e60ca7c. The target is Incoming row10 word4212/absolute byte317436, first after-audio sample,00000000 to80000000. Its retained structural status is C072_STRUCTURAL_WORDS_INSPECTED and exact refusal is `case 10 word 4212: got 80000000, modeled 00000000`. Coordinates, original/changed hashes, raw-word count and no-duplicate-raw declaration all match. This checks the actual compact control evidence and the changed word's meaning without rerunning either reader.

## Maps, containment, final gates and retained failure

All artifact maps were physically hashed with exact recursive file membership. F93 has19 mapped artifacts plus its receipt:20 files/7947582 bytes. The offline child tree has22 mapped artifacts plus its receipt:23 files/8014918 bytes. A93 has27 mapped artifacts plus the recovery receipt:28 files/8091323 bytes. Native plan and admission hashes are included through those maps; this fixture review does not substitute for an independent plan review or grant its execution.

The root recovery observation records exit0 for session44942, one offline command Job and zero host/DSP executions. Its contained Python command was created, assigned before resume and resumed, exited0, with no timeout/stdio overflow/error; stdout77 bytes, stderr0. Cleanup is verified/errors empty. The Job observation records2 total processes/0 active at primary exit and peak committed40693760 bytes. The3.8007849-second command observation describes this offline run only and is not DSP timing evidence.

Final action_error is null and errors are empty. Source postcheck records652 sources/9 tools, recovery freeze identity, and inherited639-source/original-freeze and214-file C092 closure joins. Recovery freeze02 includes every original639 source hash unchanged plus13 additive recovery/failure bindings. Critical fixture/contract/oracle/review hashes and preserved failed-attempt records physically match. This review does not claim a fresh rehash of the unrelated entire source/history chain.

Final usage age is63 seconds, ordinary allowed true, reset1793293898 and percentage floor null; the recorded launch gate age is44. Recorded resource checks have no errors: free C100144164864 versus current required97697503165, free D992615407616 versus4294967296, available physical memory40548286464, output total8782847 under67108864 and temporary0. Recorded Git growth30877669 remains below33554432. These are retained fresh campaign observations, not continuing eligibility or new capacity credits; disk/nested-file bounds remain polled observations with possible overshoot.

The initial failed invocation still exists with SHA36251d3fa3780b8c9c2bcb06f488462c81a5160516a1548821118b8deaeb21fa, along with its attempt, postcheck, root invocation/exit and FAILED_ATTEMPT_REVIEW014ca9399c6a1a125bcea0c22ec751df62f99b72a676e2e8f7b412d20edef1e5. Those files are exact freeze02 pins. Its original relative-context failure, zero child count and uninitialized usage/resources remain failed facts; the changed recovery does not overwrite them. No oracle repair occurred. C092 roots and all prior evidence were left unchanged.
