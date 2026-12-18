# C021 dependency analysis design

Source-only audit at compiler `13fa0e90c1cef04dcf9fe78bb22216a887e9767d` and frontend pin `63963bbcaf10b6cf01e1df1909239981d4a192a1`. This agent executed no compiler, assembler, test, generated DLL, or measurement. The proposal supplies a conservative diagnostic boundary; it does not authorize hoisting or predict callback speed.

## First-principles distinction

A value can produce the same word on every sample while its instruction still has an evaluation contract. Dependency invariance establishes the former. It does not by itself establish permission to change floating-point evaluation frequency, move an instruction before a zero-frame return, eliminate an eager operand, regroup an expression, or cache it across calls.

The useful first increment is therefore an offline report that answers: which external or persistent words can influence each existing scalar value, and which changes require reconsidering it? Keep that answer separate from a backend scheduling decision. A negative report is useful: it rules out attractive but unsafe reuse of an envelope, rest predicate, state recurrence, or final voice fold.

## Current source facts

`src/plan.rs` lowers the verified frontend Program into an ordered typed DAG. `value_types()` validates each operand against already available types, bounds every storage read, checks each commit, and requires F32 output. Every expression is represented by its original scalar Instruction; Select has condition and both arms. The Plan does not retain frontend owner, Rate, voice groups, or parameter names. Any dependency analysis accepting a manually constructed Plan must first call the existing verifier, rather than indexing untrusted operands directly.

The pinned frontend's `ir.rs` already defines and verifies `Constant < Prepare < Parameter < Sample` Rate annotations. Its dependency maximum includes all three Select operands; Input and State are Sample, SampleRate is Prepare, and Parameter is Parameter. These annotations corroborate a Plan-derived classification but provide no scheduling authorization. The compiler need not copy a sibling optimization pass or change its frontend pin to derive the same conservative categories independently.

`src/llvm.rs:emit_block` places exact F32 literal transport and the sample-rate load in setup, retains parameter/state volatile loads and arithmetic in the sample loop, and commits state only after all definitions. Its arithmetic, F32 comparisons and signed conversion use constrained operations with strict exceptions. `src/native.rs:encode_block` reads block sample rate once, then invokes the ordered tick body for every sample. Neither path currently performs derived parameter/sample-rate hoisting. Pure I32 operations wrap without signed-overflow assumptions; F32 unary negation and Select transport words rather than introducing replacement arithmetic.

All current kernels install mode `0x9fc0` around computation and restore the caller's complete MXCSR. Masked internal flags and normal-return restoration narrow externally observable exceptions, but a data-dependency report is not a proof that rewriting strict LLVM operations preserves their execution contract. Exceptional values, FTZ/DAZ and signed zero remain relevant even for fixed operands. Existing division must remain division; a reciprocal-times rewrite is outside this proposal.

## Conservative dependency domain

For each value retain four components, with exact storage-slot identity:

| Component | Meaning |
|---|---|
| `input` | Reads a current sample from the input stream |
| `sample_rate` | Reads the prepared/current block sample-rate word |
| `parameters` | Set of parameter slot indices read transitively |
| `states` | Set of persistent state slot indices read transitively |

Constants of every type have an empty set. SampleRate sets only `sample_rate`. Parameter(k) sets only parameter k; State(k) sets only state k; Input sets only `input`. A unary operation copies its operand's dependencies. A binary operation unions both sets. Select unions the condition, true arm and false arm. ToF32 copies its integer operand's data dependencies while retaining its separate floating-point evaluation obligation.

Do not derive dependencies from defaults, current parameter values, a selected branch, an initial state value, source names, or algebraic identities. In particular:

- `p - p` still depends on p; NaNs and evaluation semantics invalidate an algebraic shortcut.
- `input * 0` still depends on input.
- `select(false, constant, state)` still includes state under the eager DAG contract.
- `select(condition, p, p)` still includes condition and p.
- Every State read remains sample dependent, even if that slot is unwritten, committed to itself, or held by a rest Select in this particular Plan. A stronger state proof would be a separate analysis.
- Equal dependency sets say only that the same mutable inputs can matter. They do not establish equal operations, equal values, or permission to merge repeated voice expressions.
- Analyze every retained Plan value, including values not reachable from output/commit roots. Do not turn this diagnostic into dead-code elimination.

The selected three reporting scopes can be derived without losing the exact sets:

| Category | Predicate | Potential stability, subject to execution contract |
|---|---|---|
| Static | all components empty | No mutable data dependency |
| EventInterval | no input/state; sample_rate and/or parameter dependency | Stable in an event-free interval with fixed parameter words and rate |
| Sample | input set or any state set | Reconsider every sample |

Call these facts dependency scopes, not cached/hoistable decisions. The exact sample_rate flag distinguishes a rate-only dependency from parameter dependencies inside EventInterval. A Static scope can contain a nonliteral arithmetic operation; it is not a request to evaluate it during analysis. Analysis must not invoke the reference evaluator or perform floating-point arithmetic. Report local storage reads and local strict F32 operations separately from inherited strict-FP dependency; a Select or integer/Bool operation can carry an inherited strict dependency without itself being a strict F32 operation.

Use deterministic sorted sets in diagnostics. Bounds are already 16,384 values and at most 1,024 slots of each kind. Bitsets sized to the actual verified slot counts, rounded to 64 bits, give bounded unions and at most roughly 4 MiB of payload at the maximum value/slot counts, before report strings and vector overhead. A sparse alternative needs its own worst-case allocation accounting. This is compile-time work and does not belong to the audio callback. A simple coarse four-flag report is cheaper but cannot identify which parameter event invalidates which expression; preserve that limitation if selecting it. Reporting the global sorted written-state list is useful context; it must not strengthen unwritten-state scope.

## Interval and invalidation boundary

The safe initial stability domain is a nonempty event-free processing interval. It is smaller than a host callback whenever there are parameter events.

`src/host.rs:process_validated` processes up to each event offset, writes that event's parameter, and starts the next segment. `segment` skips empty ranges. Coincident ordered events therefore perform no intervening sample and the last value for a slot wins. LLVM public direct events apply all events at the segment start before calling `mq_public_body_v1`; Native direct events apply events before each tick. Any future reuse pass must honor the same first affected sample in all routes.

| Boundary | Required conservative interpretation |
|---|---|
| Zero frames / empty segment | No new expression evaluation, mode change, state commit, or parameter-dependent setup |
| Event at offset 0 | Apply ordered event words before the first sample's reusable work |
| Event inside a block | End the old interval before the event; reconsider dependent work before that offset's sample |
| Coincident events | Apply in list order; no synthetic sample or intermediate expression evaluation between them |
| Event to a different slot | Exact provenance can report which values depend on that slot; it does not mandate a particular invalidation implementation |
| New process call / partition | Start a fresh interval, even if parameter words happen to match the previous call |
| `parameters_mut` / `aud_set_param` | Observe new words on the next interval; a cache surviving calls needs explicit invalidation not supplied by Plan |
| Reprepare / new instance | Rate, state and defaults may change; fresh interval setup is mandatory |
| Reset | State restarts; reset alone does not mean parameters returned to defaults |
| Release / failed preparation | No cached computation may confer prepared acceptance |

Recomputing on every nonempty interval, rather than maintaining a persistent cache, avoids cross-call identity, rate generation, reset and parameter-mutation invalidation state. It is the appropriate first transform hypothesis if an implementation is later justified. An unsafe/raw ABI caller can supply arbitrary pointers and violate exclusive ownership; the analysis does not expand the supported concurrent-mutation contract. Volatile loads and immutable event-list rules remain unchanged.

## Voice metadata and practical audio value

At the current pin, voice shared parameters share storage slots but each expanded voice gets its own Parameter nodes. In `frontend.rs`, the group-relative parameter key maps to a common slot, then `node(Op::Parameter(index), ...)` creates a new node for the member. Note slots remain distinct per voice. `src/voice.rs` verifies exact ownership memberships, forbids sibling-state/note reads, checks per-tick rest holding, and retains the ordered left-add fold from positive zero. These checks authorize the existing expanded graph only.

Consequently, the same shared slot in two nodes gives the same dependency provenance. It does not authorize sharing an arithmetic result across voices, moving a rest condition to block start, skipping a resting voice's existing eager arithmetic, or changing mix order. The Plan-only report can deliberately avoid metadata trust and still recognize exact shared parameter indices. Voice annotations are useful for presentation only after the existing raw Program checks; they must not replace DAG provenance.

The retained C013 Poly source has concrete candidate chains: `attack * sample_rate`, `decay * sample_rate`, `release * sample_rate`, and `pitch / sample_rate` contain only parameter and rate dependencies. Envelope level also reads stage/time and therefore remains sample dependent. BLEP arithmetic reads phase, filtering reads low state, onset/rest decisions read per-voice state and notes, and the final fold depends on voice outputs. A report can expose the small coefficient chains while rejecting an indiscriminate whole-voice hoist. Counts observed from source alone are predictions until a frozen analysis runs; no gain or transformed admission follows.

## Handwritten dependency control

This is a manually specified graph, not output from the proposed analysis. Supply F32 state0, I32 state1, Bool state2, two F32 parameters, and input. Output v21; commits may be `(state0, v21)`, `(state1, v18)`, `(state2, v12)`. Expected dependency sets are deliberately not minimized by equal arms, false conditions or algebraic cancellation. In the table, constant maps to Static, prepare and parameter map to EventInterval, and sample maps to Sample; the more detailed category labels retain the distinction visible in the exact sets.

| Value | Instruction | Input | Rate | Parameters | States | Category |
|---|---|---|---|---|---|---|
| v0 | F32 Constant(+0 bits) | no | no | [] | [] | constant |
| v1 | SampleRate | no | yes | [] | [] | prepare |
| v2 | Parameter(0) | no | no | [0] | [] | parameter |
| v3 | Parameter(1) | no | no | [1] | [] | parameter |
| v4 | State(0) | no | no | [] | [0] | sample |
| v5 | State(1) | no | no | [] | [1] | sample |
| v6 | State(2) | no | no | [] | [2] | sample |
| v7 | Input | yes | no | [] | [] | sample |
| v8 | Div(v2,v1) | no | yes | [0] | [] | parameter |
| v9 | Neg(v8) | no | yes | [0] | [] | parameter |
| v10 | F32 Compare(v2,v3) | no | no | [0,1] | [] | parameter |
| v11 | Not(v10) | no | no | [0,1] | [] | parameter |
| v12 | Bool And(v10,v6) | no | no | [0,1] | [2] | sample |
| v13 | Select(v10,v8,v7) | yes | yes | [0,1] | [] | sample |
| v14 | Bool Constant(false) | no | no | [] | [] | constant |
| v15 | Select(v14,v0,v4) | no | no | [] | [0] | sample |
| v16 | I32 Constant(1) | no | no | [] | [] | constant |
| v17 | IntNeg(v16) | no | no | [] | [] | constant |
| v18 | IntAdd(v5,v16) | no | no | [] | [1] | sample |
| v19 | IntCompare(v18,v16) | no | no | [] | [1] | sample |
| v20 | ToF32(v18) | no | no | [] | [1] | sample |
| v21 | Select(v19,v8,v20) | no | yes | [0] | [1] | sample |
| v22 | Sub(v2,v2) | no | no | [0] | [] | parameter |
| v23 | Mul(v7,v0) | yes | no | [] | [] | sample |
| v24 | Select(v10,v2,v2) | no | no | [0,1] | [] | parameter |
| v25 | Bool Or(v14,v14) | no | no | [] | [] | constant |
| v26 | I32 Select(v25,v16,v17) | no | no | [] | [] | constant |

Additional small controls should put parameter/state index 1,023 in separate leaves and combine them without truncation; duplicate reads of a slot must produce one set member; different slots with identical defaults must remain distinct. Corrupt a forward operand, out-of-range parameter/state, Select type, output type, state-type extent and duplicate commit to establish verifier rejection before report production. Leave an unwritten State read in a valid graph to establish the conservative sample category. Duplicate/dead definitions must retain separate report rows.

## Controls required before a future transform

A report-only implementation needs exact dependency controls and stable output; it does not need to execute new generated kernels merely to call a classification correct. The following manually derived witnesses belong to a separately declared scheduling experiment if a transform is proposed:

1. Use `q = p / sample_rate; next = state + q; output = next; state <- next`, initial state 0, rate 8,000, p 4,000. Event p 2,000 at offset 2 gives exact outputs `[0.5, 1.0, 1.25, 1.5]` and final state 1.5. Add coincident writes p 4,000 then p 2,000 at that offset: the same four outputs must result. Test the callback as one block, two blocks at the event boundary, arbitrary subdivisions and inserted zero calls.
2. An offset-0 p 2,000 event gives `[0.25, 0.5, 0.75, 1.0]`. Event at the last legal offset must affect that last sample only. Events to a second unused parameter must not alter any sample. Invalid event order/index/offset must leave state/output/caller mode unchanged under existing admission rules.
3. Reprepare at 16,000 with initial p 4,000 gives `[0.25, 0.5, 0.75, 1.0]` from reset state. Reset while retaining p 2,000 at 16,000 gives `[0.125, 0.25, 0.375, 0.5]`. Independently check complete state and parameter words; do not compare only audible output.
4. Preserve exact division/grouping through signed zero, subnormal operands, finite rounding boundaries, infinities and quiet/signaling NaN words; include fixed parameter arithmetic in the unselected eager arm. Check all supported caller MXCSR modes are completely restored, including zero-frame calls. An exceptional-value expectation must come from an independent instruction/bit oracle, not the candidate evaluator. No analysis-only arithmetic is needed for these controls.
5. A voice control needs per-voice note events, shared parameter events, rest changes at event/sample boundaries, state isolation and ordered mix words. Shared recurrence work still executes every sample. Include voice counts 4/5/8 only when physical voice reuse/SIMD is actually being evaluated; inflating an offline Plan audit with those builds is unnecessary.

Only after exact behavior and unchanged/default machine gates pass should a separately frozen performance experiment ask whether fewer executions repay setup/register/spill costs. Existing loaded-machine counterexamples and rejected controls remain relevant. Neither candidate counts, fewer IR instructions nor stack reduction prove audio callback benefit.
