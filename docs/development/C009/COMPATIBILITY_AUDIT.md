# C009 exact frontend revision audit

Author: `/root/c009_language_audit`, separate from compiler and test authors.
Date: 2026-10-02. Status: `VERIFIED` source inspection; runtime acceptance remains pending the declared C009 experiment. This audit did not build or execute either repository, change the language checkout, or inherit upstream execution results as its own.

The reviewed transition is exactly `ef52a4ccac4463223e30ddf43c72fa12e3538d58` to `63963bbcaf10b6cf01e1df1909239981d4a192a1`. The latter tree is `588297c4c8a021832e92efc1ecd4d108316b4e1f`. All upstream reads used Git objects and per-command `-c safe.directory=...`; no working-tree revision, global configuration, or upstream file was changed.

## Source inventory and numeric contract

`git diff --stat` and the complete production diff show four changed production files: `src/frontend.rs`, `src/syntax.rs`, `src/ir.rs`, and new `src/math.aud`. The remaining twelve changed files are three documentation files, three new examples, four modified existing tests and two new test files. No production backend, host, library entry point, dependency, or ABI implementation changed.

Exact new Git-blob SHA-256 values, over their original LF bytes:

| File | SHA-256 |
|---|---|
| `src/frontend.rs` | `042c3998d10e3648bd55288f3d753093cad318e2ef145feda970b3cdfb73d6af` |
| `src/syntax.rs` | `0ebe733b33a5da4812a40f4bea31e70da319b06e705f0e853c3f00db626383b4` |
| `src/ir.rs` | `6043ca78817af5d6467d6cb57b7196547512dd02b43f0672bbde27542e11ec8e` |
| `src/math.aud` | `4111a2d362a3689d20fa8946a91130745ba342c7dee40f5a789d9343358dbb51` |

The existing `Type`, `Value`, `Op`, dependency and remapping vocabulary is unchanged. As an additional direct byte comparison, the `ir.rs` section from `pub fn binary_type` through immediately before `impl Program` is identical in both commits: 2,021 bytes, SHA-256 `64af515d66cdb14c4940a2377a7171c9f6065b9cc01c5725f215dd3420404d6d`. The tail beginning `fn canonical`, including `module_f32`, `fold_unary` and `fold_binary`, is identical: 3,600 bytes, SHA-256 `b682151a16162ce41f74367a7ca41b96840b1da67d54061ad2a9604085021a66`. `src/lib.rs`, `src/backend.rs`, `src/host.rs` and `Cargo.toml` also compare byte-identically.

Consequently this transition does not authorize a numeric-policy change. It retains wrapping i32 arithmetic, signed integer comparisons, explicit i32-to-f32 conversion, f32 arithmetic under MXCSR `0x9fc0`, DAZ/FTZ behavior, ordered comparisons except unordered `!=`, eager expression dependencies and exact selected-word transport. The compiler's existing scalar Plan remains capable of representing every new non-delay operation.

## Every changed frontend mechanism

At the new revision, `src/syntax.rs:70-102` reserves exactly ten additional declaration names: `voices`, `note`, `rest`, `when`, `sin`, `sin2pi`, `tan`, `tanh`, `exp`, `exp2`. Old programs declaring those names can now reject. Successful or rejected corpus compatibility must explicitly distinguish that intended change. The processor-field diagnostic also expands its accepted-field list.

`parse_builtins` permits the six math function declarations only in the built-in parsing mode; ordinary source parsing retains the declaration prohibition. Processor AST records gain `groups` and optional `rest`. A voice count must be a decimal integer literal from 1 through 128; rest syntax is `rest when expression;`, at most once per processor. Notes parse as fields and are checked as initialized f32 by lowering.

`src/frontend.rs:15-28` caches parsing of the fixed math source in `OnceLock<Result<Ast>>`. Its functions are added to the function-definition map. `function`/`inline` at lines 346-431 preserve ordinary function checks and recursion/depth limits, enforce one f32 argument for a math call, temporarily hide user global constants, and give every generated built-in node the call's source span. Both temporary settings are restored when inlining returns; user functions called afterward again see the user's constants. Ordinary initializer restrictions remain unchanged: initializers cannot call math functions or user functions.

Processor scope now scans a rest expression as well as its body for referenced global constants. Scope separates ordinary children and voice groups, and checks duplicate/reserved instance names. A group call is mandatory exactly once per tick, like an ordinary child call. A processor declaring a note or rest cannot be the selected entry or an ordinary node. Such non-entry processors receive a one-voice standalone semantic check while every declared function and processor continues to be checked, including unused declarations.

## Flattened voice semantics and bounds

`src/frontend.rs:765-871` implements a group with ordinary IR, retaining these observable contracts:

- Notes are allocated before shared parameters, voice-major and then field declaration order. Note owners/names are `Group[k]`/`Group[k].field`. All voice-root and child parameters are shared once per group, with owners `Group` or `Group.child`; each member gets separate root/child states owned by `Group[k]` or `Group[k].child`.
- Every member receives the same already-lowered group-call arguments. A common input can be a caller expression reading parent state, parameters or an earlier group's result. This is legitimate source behavior and must survive a structural validation gate.
- The sum starts from the positive-zero f32 constant. Without rest, each step is `previous_sum + member_output`, in ascending member index. With rest, the step is `select(rest, previous_sum, previous_sum + member_output)`. Adding a selected zero is not an interchangeable implementation of skipping an addition, particularly for selected payloads, NaNs and signed zero.
- Rest is decided from start-of-tick state and current note/shared-root parameters before body assignments. Its expression must be Bool and cannot read input or delay taps, call nodes/groups, or read later locals/output. A resting root also holds all of its children's states. Each existing write produced during that member's expansion becomes `select(rest, state_read(slot), next_value)` of the slot's original scalar type. Unwritten state already holds and requires no fabricated write.
- Rest with a delay write is rejected. Voice groups inside a voice, including through an ordinary child, are rejected. Groups inside ordinary non-voice child processors remain permitted. The compiler continues to reject all delay/table lowering.

The new limit is 1-128 members per group. Unchanged aggregate limits remain 16,384 IR operations, 1,024 state slots, 1,024 parameter slots, 1,048,576 expansion visits/instantiations summed over standalone checks, expression depth including inline calls 1,024, and function/processor expansion depth 32. Notes count as ordinary parameters. Voice expansion and math inlining consume these same budgets; adopting the frontend does not lift any bound or guarantee 128 useful audio voices.

Current compiler `Instance::process_events` applies every equal-offset event in order before processing that segment; its Tick and Block paths commit persistent state per frame. This existing boundary is the mechanism that can satisfy rest-after-events. Its runtime correctness on the C009 fixtures still requires execution evidence.

## Metadata trust and the minimal admission gate

`Program` gains `voices: Vec<VoiceGroup>`, with member outputs/rest nodes, owned state/delay indices, per-member note indices, shared parameter indices and final sum. The IR verifier at `src/ir.rs:450-497` checks count, note-row width, output/rest types and ownership of listed slots. It does not prove unique or complete membership, exact ordered reduction, complete rest gating, or sibling dependency isolation. Constant folding and dead elimination remap these references; dead elimination deliberately keeps annotated group outputs and rest nodes live. The current compiler invokes the unchanged library `compile` path, which parses and lowers in a 16 MiB scoped thread and does not run either optimization pass.

The agreed C009 compiler-side guard checks the exact raw construction before discarding its annotations: unique canonical member owners; unique and complete note/shared/state membership by owner; the exact positive-zero ordered Add/Select chain; every existing resting-state commit's same-slot State/Select hold; valid rest closure; and no sibling-member state/note reads. Root owns its implementation in `src/voice.rs`. This contract matches the reviewed source shapes without requiring a new Plan field or identity schema; implementation and runtime acceptance are separately reviewed.

Two constraints are essential to avoid rejecting honest programs: gate only existing commits, since held state may be unwritten; and permit shared caller-input dependencies in member output/next-state closures. A blanket prohibition of foreign state/parameter dependencies would reject valid groups fed by parent state or an earlier group. Rest closure is narrower: its own root state and notes, group-root parameters, constants, sample rate and pure operations. Child-owned state/parameters are not lexically accessible to root rest. The proposed guard is specifically for the unoptimized frontend shape; accepting annotations after folding or custom IR rewriting would require a separately defined contract.

For this slice, ordinary nodes and writes remain the executable meaning, and annotations remain admission diagnostics rather than optimization scheduling or module identity. Future SIMD, physical rest skipping or voice-layout changes must re-establish alias, ownership, state migration and reduction-order contracts; this audit does not approve those transformations.

## Math definitions and evidence limits

The six source definitions are `sin` at `src/math.aud:1`, `sin2pi` at 14, `tan` at 26, `tanh` at 38, `exp` at 50 and `exp2` at 85. Reading all 117 lines establishes that they use only f32 constants/arithmetic/negation, the existing comparisons and Select. They add no runtime external call, new operation or persistent state. The rounding-offset reductions and exp scaling ladders depend on exact intermediate f32 operations: reassociation, reciprocal substitution, FMA contraction and host math-library replacement are not authorized by this revision.

Upstream accuracy maxima, exhaustive all-2^32 pointwise equality, cost and voice-stack observations remain `REPORTED_NOT_REPRODUCED` here. Reading their tests supplies useful witnesses, not local execution proof. C009 should use independently prepared pointwise outputs and exact special-value witnesses across the actual four backend configurations and Tick/Block paths, plus source-definition/hash binding and old-fixture compatibility. A wrapping digest is a regression fingerprint; it does not prove pointwise equality. A sampled pointwise campaign does not prove an exhaustive accuracy bound or performance advantage.

No source-inspection blocker was found for a bounded pin update with the structural guard and declared runtime gates. Admission is conditional on the independent review and execution results; this document alone does not change the Cargo pin or certify the new compiler.
