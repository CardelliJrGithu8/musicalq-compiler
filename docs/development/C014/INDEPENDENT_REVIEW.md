# C014 independent review

Reviewer: `/root/c014_review`. Date: 2026-10-06. This reviewer inspects source and retained data only; no compiler, assembler, tests, generated module, or timing campaign is run by this reviewer.

## Initial bounded mechanism

The existing internal LLVM block emitter materializes each F32 constant once in setup through an empty side-effecting inline assembly expression with an SSE register output tied to its input and a memory clobber. Each occurrence gets its own opaque SSA result, even when its exact 32-bit payload matches a previous occurrence. The tick emitter remains a separate scratch baseline.

The candidate may intern these setup-only F32 literals by exact `u32` payload and use the first occurrence's opaque SSA result for later occurrences. Signed zeros, every NaN payload/sign, infinities, and subnormal payloads are distinct unless their complete words match. Bool and I32 constants, parameters, state reads, input, sample rate, arithmetic, comparisons, selections, commits, and output are outside the map. No semantic Plan or public layout/descriptor mutation belongs to this change.

At actual execution the empty assembly template performs no instruction: its tied register retains the supplied bits. Therefore replacing several identical setup identities with one identity can preserve each constant's runtime bits while reducing the number of opaque values presented to LLVM. This is a source-level mechanism argument, not proof of resulting stack admission or speed. The emitted loop must retain every original operation and its grouping, dynamic-rounding constrained intrinsics, eager selection, deferred state commits, volatile memory operations, and full MXCSR setup/restoration.

All removed memory clobbers occur in the literal setup region, with no parameter/state/input access between them. The original MXCSR barriers before that region and all loop memory operations must remain. This narrow change does not establish thread synchronization or concurrent mutation semantics.

The [LLVM Language Reference](https://llvm.org/docs/LangRef.html#inline-assembler-expressions) defines the tied-register and memory-clobber constraints; its [constrained floating-point section](https://llvm.org/docs/LangRef.html#constrained-floating-point-intrinsics) specifies dynamic rounding and strict exception behavior. Those attributes restrict transformations but do not by themselves prove the required emitted operation order or numerical contract. Actual numerical and machine-byte checks remain necessary.

## Acceptance requirements

- Explicit internal LLVM option only. Legacy/default tick and block bytes, Native/NativeAllocated behavior, public admission/rejection, canonical Plan/query identity, frontend pin, and ABI remain unchanged. Unsupported option combinations fail before output-directory creation.
- Deterministic first-occurrence mapping by exact payload. Independently parsed emitted IR must show the same tick function and identical loop instructions after only constant operand canonicalization; setup saves/mode/loads/restoration remain exact.
- A frozen independent numerical witness exercises repeat literals, typed state, simultaneous commits, coincident events, partitions/zero calls, full MXCSR modes, exact signed-zero/subnormal transport, and the existing constant-folding failure mechanism. A Plan evaluator comparison for Poly is additional differential evidence, not an independent oracle.
- Actual O0/O3 linked prologs, epilogs, GP/XMM preservation, unwind records, helper absence, and stack/spill observations are inspected. Smaller logical counts establish neither actual admission nor timing.
- All inherited required byte/regression/data gates remain mandatory. Every failed attempt is retained with exact producing sources, executable, logs, and outputs before any focused repair and fresh campaign.

Full production, test, protocol, and recorder/validator acceptance remains pending. No compiler execution or generated-code acceptance follows from this initial review. No public LLVM admission, speed, broad parity, realtime, DAW/KEEL, listening, or cross-platform conclusion is admitted.

## Production and witness source inspection

The three production diffs preserve the original tick emitter and the Legacy dispatch of `llvm::emit` and `artifact::build`. The Interned-only map begins as identity indices, updates only `Instruction::Constant` through exact `u32` keys, and retains the first source occurrence. All block operand sites use the same canonical accessor. Other instruction forms, loop emission, terminal uses, Plan, and descriptor construction remain intact. CLI and non-LLVM API opt-in requests reject before output-directory creation. Candidate metadata is added only after explicit Interned selection; default metadata bytes remain the original format.

I independently counted constants from the retained C013 Poly Plan text without running a compiler or using the candidate's map: 361 F32 constant occurrences, four exact payloads, and 357 duplicate identities. The representatives are:

| Word | First value | Occurrences |
| --- | --- | --- |
| `00000000` | v0 | 161 |
| `3f800000` | v36 | 184 |
| `40000000` | v170 | 8 |
| `3e4ccccd` | v201 | 8 |

The unchanged 2,049 semantic values and 64 persistent words remain required. This count supports the pressure hypothesis but predicts no actual stack outcome.

The four new test sources and [held-out declaration](held-out.md) were reviewed before execution. Their independent source scan, parsed opaque setup bindings, exact tick prefix, and normalized loop comparison do not use the production map as expected data. The test-owned manual Plan has 30 literal transports and five arithmetic commits. Exact NaN payload/sign and signaling bits are transported without NaN arithmetic; the tie, positive/negative normal underflow and positive/negative denormal operand arithmetic have separately declared words. Six complete caller MXCSR words include both changed rounding modes and sticky status bits.

The shortened typed witness removes exactly `half8` through `restored299` and changes only the held-state terminal reference to `restored7`, while retaining its own actual source and original C013 source/oracle hashes. For the frozen dyadic inputs every removed half/double pair is an exact normal identity; negative zero keeps its sign. The original independent eight-frame table therefore remains a valid oracle for all five simultaneous state transitions, parameters and output. Its routes, partitions with zero calls, coincident events and three rates are retained. Poly's additional trace is correctly labeled a Plan evaluator differential.

No production or test source blocker was found in this inspection. Complete protocol/recorder/validator acceptance and execution remain pending. The initial raw reader was reported to root before execution because an LLVM leaf can lack a `.pdata` entry altogether and rejected helper objects retain disassembly in command logs rather than an emitted disassembly file. Those issues must be resolved without relaxing machine-byte or retention gates.

## Final pre-execution acceptance

`C014_PRE_EXECUTION_REVIEW_PASS`

The complete production, four test sources, actual frozen shortened source, witness declaration, protocol, recorder, validator, and root raw reader are accepted for one fresh numbered root-run campaign. No unresolved source/protocol blocker remains. This accepts execution of the bounded gate; it establishes no successful compiler, generated image, or audio result yet.

The initially identified reader/schema issues were repaired before any C014 compiler or generated execution. Both absent-leaf and present zero-operation unwind cases now bind a contiguous linked instruction extent to the raw PE bytes and reject stack/nonvolatile/call use. Every linked listing is retained and hash-bound. Nonleaf actual prolog/epilog operations must match unwind; unknown shapes remain rejection. Every retained object, including unsupported-call diagnostics lacking a producer disassembly file, receives its own root-owned decoding. The validator requires the complete DLL population times both tick/block functions, all object diagnostics, exact frozen audit-source hash, and all decoding hashes. Its report schema now agrees with the root reader. The recorder separately binds all CLI DLL/IR/descriptor bytes and recomputes the complete producing-source inventory after execution.

The required release groups are `[10,8,1,13,8,8,4,4,1,5,1,6,8,9,8]`, totaling 94 tests. The independently retained predecessor population is 817 complete binaries: 508 `.bin` and 309 `.dll`. All must match their original accepted bytes. Six descriptor-derived IR pairs cover edge, fresh, and Poly at O0/O3, including diagnostic rejected shapes. Candidate Poly O3 admission is mandatory; only the predeclared Poly variants may reject at the unchanged unsupported-call gate. Every successful variant receives the complete numerical/routes/FP checks; a rejected DLL must not be loaded. The exact 8,536-byte public Poly admission boundary remains unchanged.

The recorder retains an immutable review snapshot and every producing source before the first compiler command; it verifies all pre-existing artifacts, C003-C013 historical evidence, prior failed attempts, predecessor and producing CLI hashes. Any required failure must be retained with its complete source/log/artifact chain, repaired only for its demonstrated cause, and reviewed again before a fresh numbered attempt. Neither the finite oracle, diagnostic policy, complete byte gate, frontend pin, nor stack/helper criterion may be relaxed after seeing a result.

I independently verified the actual shortened source is precisely the declared splice and retains SHA-256 `ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189`. Python source inspection used AST parsing only; no script main, compiler, assembler, test, generated module, or timing ran in this review. No C014 attempt directory existed during final acceptance. Inspected material boundaries are:

| File | SHA-256 |
| --- | --- |
| `src/llvm.rs` | `ca48b8325d89f9b00077058455935fdd8665dea1a9648c0f4945cccdf831360e` |
| `src/artifact.rs` | `a743105dce8ec6f7bc34d816ef0c1805286df42447a3e78719b7c11534fd01d2` |
| `src/main.rs` | `e08b4eb65d9c6728c3dd7d001ec6a0d06d2fd7534aa1c60a2c4ce1aea9a315cc` |
| `tests/llvm_literals.rs` | `3e816ab646a8f32a654bec056ecd6d5df067d273f5c9355de214ff8e53f58745` |
| `scripts/record_c014.py` | `e5cbd7538e3d63808a2f3b807f9a8e9f3a402f3cbb60d4b38b058298fcfd193a` |
| `scripts/validate_c014.py` | `4805cfe201b7ba19fddde50a79989f9f9abc09c84ae03411dce599f6e9d64133` |
| `scripts/audit_c014.py` | `65509d58335b17be24d56b383ebd60129347169f17d4be0df84e0b6373d395d8` |
| `docs/development/C014/EXPERIMENT.md` | `94242a00d7ccf83a50190bd5729fcc0ea8dddc4fd1a1ca18dc8923dc8f9e3aae` |
| `docs/development/C014/held-out.md` | `26e1f089a362d1dfda70f4d2cff8bde1cde1034fe79d00a870c770a54f39d557` |

After the campaign I will independently inspect retained raw PE/COFF instructions/unwind and the complete result/hash chain using my own data readers. Root's sole execution ownership remains unchanged. No timing, public LLVM storage admission, broad parity, realtime, concurrent mutation, DAW/KEEL, listening, or cross-platform result is accepted by this pre-execution review.

## Attempt 01 retained dependency rejection and renewed acceptance

`C014_SOURCE_PROTOCOL_REACCEPTED_AFTER_ATTEMPT_01`

Attempt 01 rejected Cargo dependency resolution before Rust compilation. The single locked offline CLI command exits 101 and reports it cannot check out the exact pinned local frontend while offline. Its retained log is SHA-256 `0a77ab061d416f7d531878c6e513ba49a98ac000f5cce3f77b6fa82271a07fac`; the original rejected status is `0f6f6795d9260c1e3efc566dab35e919250d864136770041c8e05e99b2f9351d`. No producing CLI, test body, assembler, generated module, or timing ran. This is an environment/access rejection and establishes no candidate correctness failure or successful build.

I independently verified all 118 pre-execution source/review archives, all 118 retained artifacts, the command-log hash, and the exact equality of pre-execution/current/post-failure producing-source hashes. There is no producing-source drift. The new [cause note](evidence/attempt-01/ROOT_CAUSE.md), SHA-256 `b77b08cf410e22821c2d6ee1213cfcc2ea3f3c2f763236a8101c959c6c99ffc9`, distinguishes root's reported cache inspection/metadata success from a precise Cargo failure diagnosis.

The same full locked offline recorder/build/test commands are accepted for one fresh attempt 02 with approved access to the existing local tool/cache files. Preserve attempt 01 unchanged. No dependency, frontend pin, compiler/test/oracle source, numerical policy, 94/817 gate, mandatory Poly O3 admission, or raw stack/helper criterion changes. The cause note and renewed review snapshot must join the fresh frozen evidence. Any further rejection requires its own retained cause and renewed review before another campaign.

## Attempt 02 retained collector rejection and renewed acceptance

`C014_SOURCE_PROTOCOL_REACCEPTED_AFTER_ATTEMPT_02`

Attempt 02 built the producing CLI and passed all 94 release tests, then the required collector rejected equivalent Windows DLL path spellings. The original collector compared `Path.resolve()` strings, one of which retained the extended `\\?\` prefix. This is a retained-data identity defect. The successful numerical test log does not by itself satisfy the complete recorder protocol.

I independently checked both zero-status command logs, their 94-test groups, all 119 source/review archives, all 4,279 retained artifacts, and the producing CLI hash `7ee139c15b7b73d76c81a18e99878561a1ec3bd9c9768225a4c1c88c15b19cf1`. I separately rechecked all 817 complete inherited binaries against their accepted C013 files. The actual edge-matrix DLL pairs resolve to the same existing files through `samefile`, without changing any hash or numerical word.

Comparison against the immutable attempt-02 source archive proves exactly one producing-source edit: the collector assertion changes `Path(row["dll"]).resolve() == base.with_suffix(".dll").resolve()` to `Path(row["dll"]).samefile(base.with_suffix(".dll"))`. All other producing source hashes remain exact. The repaired collector is SHA-256 `23d614981f40ae1423b126ee268802320dfed2518f40beaf4fe6e0b18bb7931e`; the original rejected status is `ff73f5e704dd886aa1e4c65199f29451d9cdf54061b1b7865f2e7f2d82f44d3a`; the [cause note](evidence/attempt-02/ROOT_CAUSE.md) is `ac332c40049bc06c27adbd8dff74509e201225f30fa7a4b203a1acd3a7a723fd`.

The focused file-identity repair and original complete protocol are accepted for one fresh numbered attempt 03. Preserve attempts 01/02 and freeze the new cause/review snapshot. Production, tests, finite oracle, frontend pin, the 94/817 gate, predeclared Poly outcomes, strict helper admission and raw reader remain unchanged. This repeat is required by the original postcollection-failure protocol; it adds no numerical cases, adjusts no threshold, and measures no timing. Independent actual machine/unwind inspection still remains pending.

## Final independent retained-data acceptance

`C014_INDEPENDENT_RETAINED_DATA_REVIEW_PASS`

Attempt 03 satisfies the bounded C014 acceptance protocol. Its execution record is SHA-256 `ac2886180fff5d52d7de02c9ad05ff2fa85eda28cb00894760c733a7796a2599`; the producing CLI is `7ee139c15b7b73d76c81a18e99878561a1ec3bd9c9768225a4c1c88c15b19cf1`. I independently verified the 120 frozen source/review files and archives, 8,677 retained artifact files, 255 historical evidence files, eleven prior-attempt files, both successful command logs, exact 94-test groups, and all 817 complete inherited binary pairs (508 `.bin`, 309 `.dll`). Current producing sources retain their reviewed hashes, including the sole approved `samefile` collector repair. The dependency pin and original finite numerical expectations remain unchanged.

My independent raw-descriptor scan reconstructed all six O0/O3 IR pairs without importing the production emitter or its mapping. Edge reduces 30 literal identities to 15 exact words, fresh 17 to three, and Poly 361 to four. Each tick function and query body is exact; each block loop is exact after only replacing repeated constant references with the first occurrence. Setup differs only by the declared duplicate identities. Strict arithmetic operations and their grouping, state/input accesses, deferred commits and full MXCSR handling remain. The complete-word edge witness, independently declared typed eight-frame oracle, routes, partitions, events and rates passed in every accepted variant. Poly's numerical trace remains additional evaluator differential evidence. Actual CLI/API DLL, IR and descriptor bytes match, and both quarter-value renders contain the exact declared 48 sample words.

The final root machine report is SHA-256 `68fc627101e9ee25b0a175ea7bcf8eafad3f9e69e371f382b9be4274b54902ca`. I independently inspected all fourteen accepted DLLs and their twenty-eight tick/block functions using data-only PE/COFF readers that do not import the root audit implementation. Raw image headers, exact exports, absent imports, executable/nonwritable code, runtime-function ownership, unwind entries and linked instruction bytes agree. Every instruction listing completely covers its function extent; every direct branch lands at an owned instruction boundary; no accepted function calls a helper. All nineteen framed functions have complete prologs matching their raw unwind operations and every actual return has the full inverse restores, stack release and GP pops. All nine functions without unwind entries have no stack, nonvolatile-register or call use. Actual aligned XMM save slots are aligned and within their frames. All fifteen retained objects and their independently retained disassemblies are hash-bound.

The observed Poly stack outcomes are:

| Internal LLVM variant | Tick frame bytes | Block frame bytes | Outcome |
| --- | ---: | ---: | --- |
| Legacy O0 | 2,400 | 4,968 | Rejected object; actual `__chkstk` call; no DLL |
| Interned O0 | 2,400 | 3,528 | Accepted |
| Legacy O3 | 24 | 1,944 | Accepted |
| Interned O3 | 24 | 536 | Accepted |

The rejected Legacy O0 object contains an actual relative-call relocation to `__chkstk`, and its block frame is 4,928 allocation bytes plus 40 push bytes. The accepted Interned O0 block uses 3,488 plus 40; Interned O3 uses 472 plus 64; Legacy O3 uses 1,880 plus 64. The largest accepted actual frame is 3,528 bytes, below the unchanged exclusive 4,096-byte gate. This demonstrates selected internal LLVM admission and frame reduction, not a speed result. No rejected DLL was produced or loaded. The original 8,536-byte public Poly preflight rejection remains unchanged.

The frozen original machine reader's rejection and partial decoding remain retained. The separately declared [read-only repair review](evidence/postcheck/reader-review.md) accepted the exact replacement source and delivery adapter before first use. The completed independent review confirms its three demonstrated shape corrections: zero-displacement XMM saves, a permitted call-free frame without universal stack alignment, and a real epilog preceding cold blocks. Complete bytes, all actual returns, direct branches, unwind/register preservation, import/helper absence, populations and the original frame bound are still checked. No producing source, oracle or binary changed for that repair; no additional generating campaign was run. Both the replacement reader and delivery validator passed the actual retained data.

This review accepts only the explicit internal LLVM block exact-word interning option and its selected finite contracts. Default/tick/native/public behavior, canonical Plan and ABI remain the preserved baseline. No performance timing, general numerical parity, public LLVM storage admission, concurrent mutation, realtime deadline, DAW/KEEL integration, subjective listening or cross-platform conclusion is established. This reviewer executed no compiler, assembler, test, generated module or timing campaign.
