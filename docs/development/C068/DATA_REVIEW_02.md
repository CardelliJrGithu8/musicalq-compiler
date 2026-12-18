# C068 retained compile/assembler data review 02

Status: **ACCEPTED — three qualified methods across two producing attempts: two retained passes plus one changed-method pass.** The first campaign remains **2 passed / 1 failed, exit101, overall failed**. Independent file/JSON/SHA-256, direct COFF and raw-source/listing inspection only; no project/helper import, model/test/compiler/assembler/auditor replay, linking, host or generated-code execution by this reviewer.

## Actual successor and source binding

The new command selects only `c068_original_event_object_matches_trusted_assembler`, with offline/locked/lib/one-thread arguments matching freeze02. Actual exit is **0**, command elapsed **11.459861600014847 seconds**; receipt QA-section interval is **11.462273499986622 seconds**, neither a DSP benchmark. Raw stdout contains exactly its single named pass and **1 passed / 0 failed / 0 ignored / 0 measured / 50 filtered**, test interval0.17s. Neither old passed-method name occurs, and the only new test output directory is `c068-object`. Cargo stderr contains successful compilation and the existing unused-method warning, not a compilation/test failure.

All **1034 current source/input/tool pins** and **24 receipt artifact pins** match physical files; all **958 original pin identities** remain unchanged, including the inherited861. Declaration's complete source map equals freeze02 and binds the exact accepted source record. Receipt/declaration/freeze `first_campaign` records agree and bind the immutable first logs, failure and final gates; they explicitly retain overall_pass=false. Current qualification metadata records one new pass, two preserved passes and three qualified methods. The root retained verifier agrees without replay. The current acceptance selects corrected producer05; producer04 remains a superseded historical review, not the execution candidate.

## Original/trusted representation

All three new original files equal their complete first-attempt counterparts: **3555-byte bin**, **4288-byte object**, **20045-byte assembly**. Even the4391-byte trusted object is identical to the retained first trusted object. The new test correction changes only the expected symbol metadata, never either generated object's bytes.

Directly read both current COFFs. Each has exactly ten global names, storage2, .text ownership and matching starts **0,201,440,657,834,1033,1749,1880,3081,3237**. Original symbol kinds are all **0x20**. Trusted kinds are **0 for the first eight wrappers**, **0x20 only for completion Info/read**. The retained assembly's `.globl` versus explicit `.def/.type32` declarations explain this strict mixed pattern; no either-kind normalization was applied.

Complete executable text matches, SHA **`c7f704f30fba96c506ecf40260b4696312d71752f092d7748d811ad359bd32f2`**, with no text fixups. Both xdata sections equal all16 literal bytes **0104010004e200000107020007011300**, with no xdata fixups. All six kind3 pdata meanings independently resolve through each object's own section table: sites0/4→.text1033/1749,8→.xdata0,12/16→.text1880/3081,20→.xdata8. Runtime ends are the next named exports. Ordinary120 prolog/epilog are **4883ec78 / 4883c478c3**; event152 forms are **4881ec98000000 / 4881c498000000c3**. Original has the required three sections; trusted's additional .data/.bss are empty.

Assembler, disassembler and readobj saved statuses are each `exit code: 0`, with empty tool stderr. Listing/unwind copies equal the corresponding raw tool stdout. Listing counts are two SETNE, two STMXCSR, four LDMXCSR and zero CALL tokens. These are bounded static/assembler observations, not interpreted-machine semantics or a runtime FP restoration result.

## Preserved successful methods and gates

`FAILED_ATTEMPT_REVIEW_01.md` independently established the valid first-attempt oracle and source/preservation data. Their unchanged actual Plan has five values, completion roots **3/1/2**, output4 and write(0,3); the **224-byte** descriptor ends `[1,3,1,2,0,1]`. Public44/private48 and independently derived75-byte FNV fingerprint **12575451** remain exact. The actual model-method pass covers four literal frames/seven events, first flags3 across five raw Bool seeds, wrong Incoming/quiet0 flags1 and explicitly modeled partitions/domain checks. Its summary is not an observed generated-machine trace. The four retained single-byte capture-shape changes and **18 complete historical emission comparisons** remain valid under the preserved first-attempt inventory and retained verifier; neither old method reran. No fresh oracle/contract files are represented as second-attempt observations.

Actual command/final usage samples share observation **1792560009**, ordinary permission true, remaining65 as metadata, matching unexpired reset **1793135604**, ages **20/44 seconds**, null percentage minimum and empty reasons. Final source/history, resource and usage errors are empty. Recorded before/after C free bytes are **187,540,283,392 / 187,462,402,048**, above required **111,062,845,367**; D is **1,251,440,353,280**, above **4,294,967,296**. All attempts remain charged to the original shared caps. Samples are regular-file/free-space observations, not capacity reservations or peak measurements. The native root is absent.

This completes the bounded Computed emission/assembler slice with unchanged production emitter, not machine admission, a generated DLL or host/runtime qualification. Eight named finite end-to-end profiles remain and zero full Legacy18 cells close. Private instruction ordering, arbitrary programs/floating-point behavior, large public blocks, two physical instances, real-time/performance, listening and production claims remain open. Earlier staging/freezing failures and the failed first producing campaign stay preserved separately.

## SHA-256 records

| Record | SHA-256 |
|---|---|
| Freeze02 | `41ad10c17c89be75d36956868b285f8673dd5d2d80fb2e49659f3a90ffd774a6` |
| Source acceptance02 | `99cef182bb3e7cf7824dd07042bedb708a124b5d0557f0a0d9efdfca2c33ec05` |
| Declaration02 | `b1fb36a1df46504174b0e4f8aab45328af67ce7e8db5f6a2167482cd7ba662b6` |
| Receipt02 | `26c18c052f09a14baf02a63e9f752adee11af270a84c0bff3387888f190f75b9` |
| Current command | `89142b1ffea533a3bd08cd461589327a4c08ab212403c714286795c01d2d4652` |
| Current stdout | `39d95380f60ea5069554c4068d7c62ae75cabb101ec44757d4b1f20977c4af10` |
| Original object | `ecbf141df5c4cac93d0f790b2f4b681de0c6c0c444fe41b0056d5c6c068627c5` |
| Trusted object | `154ff06d160bde20e2f7d3211991102b7a257772239ed80b5fcb15910d544c29` |
| Original assembly | `9092defcd5234976d660a5777acce6024e05587e54070aad317815cbcc37d0cc` |
| Final gates02 | `969b9554e22dc6d39b5df1d9356006d515b1f8dbdc542c62245c3a9ba874503b` |
| Retained verifier02 | `f3271d576e9c3d3cd97abddeff73195c35d98497c19ab9e3a5a39066ac020494` |
