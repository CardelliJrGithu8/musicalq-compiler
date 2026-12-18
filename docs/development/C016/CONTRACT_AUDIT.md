# C016 independent public literal contract audit

2026-10-06. Source-grounded review of the proposed explicit public SSA literal policy. This audit does not compile, generate an artifact, run an evaluator, load a module, or predict machine admission. It reviews the authored production diff in `src/llvm.rs`, `src/public.rs` and `src/main.rs` against the accepted C015 source boundary.

## One question, with C015 held fixed

C014's block emitter already shares opaque F32 literal setup by exact `u32` words. C016 asks whether applying that mechanism to the accepted C015 public SSA body reduces the remaining Poly O0 frame pressure enough to admit its ordinary and event processing exports. The actual no-helper, no-import and strict stack/unwind gates decide admission. Fewer setup identities or a smaller declared frame cannot decide it.

Keep C015's `N + 2` private context, saved/mode offsets `4*N` and `4*N + 4`, public instance, complete semantic Plan/descriptor, event segmentation and SSA-only `"no-builtin-memset"` attributes on `aud_prepare` and `aud_reset` unchanged. Literal promotion is an independent explicit policy, not a new layout. Reuse immutable C015 Legacy Poly outcomes and generate only the declared Interned counterparts. Preserve any genuine O0 helper/frame rejection; do not substitute a smaller synth or relax the gate. O3 ordinary/event admission and exact behavior remain mandatory comparators. This question has no runtime-speed criterion.

## Source mechanism and API propagation

`llvm::emit_block` scans Plan values in definition order. Only `Instruction::Constant(bits)` participates in a first-occurrence map keyed on the complete `u32`. An Interned body removes a duplicate literal's two setup instructions and uses its first representative SSA value wherever that constant is referenced. It retains the representative's `bitcast i32 ... to float` and opaque empty-asm identity. It does not intern parameters, state, input, sample rate, Bool/i32 literals, arithmetic expressions or results.

Thus `00000000` and `80000000`, distinct subnormal signs, distinct NaN payloads, NaN signs and signaling/quiet bits remain different keys. No float equality, float formatting, canonicalization, reassociation or arithmetic folding belongs in this map. Ordered constrained arithmetic/comparisons, eager selections, bitwise negation, typed operations and all deferred commits/output retain their original instructions. Setup still occurs after the nonempty guard and FP installation for each body invocation. Sharing does not extend across calls or event segments.

The minimal authored path passes `Literals` directly to the existing crate-only `emit_ssa_block`, which has one public-emitter caller. It does not need an unused crate-only Legacy wrapper. Existing externally callable APIs retain Legacy delegation:

| Entry point | Literal policy |
| --- | --- |
| `public::emit_llvm` | Legacy |
| `public::emit_llvm_with_events` | Legacy |
| `public::build`, `build_with_events`, `build_with_options` | Legacy |
| `emit_llvm_with_literals`, `emit_llvm_with_events_and_literals` | Explicit argument; Interned requires SSA layout |
| `build_with_literals(program, backend, directory, opt, events, storage, literals)` | Explicit argument; Interned requires LLVM and SSA storage |

The event entry point passes the selected complete ordinary IR to the unchanged `public_events::emit`. Both public processing exports therefore invoke the same selected `mq_public_body_v1`; the event emitter does not choose a second policy or change preflight, state copies or same-frame event order.

The CLI keeps existing internal LLVM build/render interning and adds only `build --abi public --backend llvm --public-storage ssa --llvm-literals interned`. Reject public Legacy/Compact interning, native/native-allocated interning, public render and non-build/read-only command combinations before output-directory creation or tool execution. Unknown/missing option values and invalid optimization retain explicit failures and no fallback. The old C015 CLI rejection row must now select Legacy public storage: its formerly rejected SSA+Interned combination is precisely this new opt-in.

The authored SSA metadata preserves the old exact text when literals are Legacy. Interned alone records `llvm_literals: interned` and the exact-word, first-occurrence, public-SSA-block scope. Default public/internal binary comparisons and explicit Legacy API/IR comparisons remain mandatory; source inspection alone does not prove byte preservation.

## Exact structural conservation

For each declared short, payload and Poly case, retain complete ordinary/event Legacy and Interned IR, not only the optimized body. Reconstruct the expected first representatives from descriptor/Plan constant words using an independent source-order scan. Require the exact complete setup occurrence list in Legacy and first-occurrence list in Interned, with one correctly paired opaque identity per retained word.

Produce the expected candidate from Legacy by removing only the two exact setup lines for each duplicate F32 literal, then replacing only `%vN` tokens belonging to those constant occurrences with their first-source representatives. Compare the entire resulting IR byte-for-byte with Interned. This proves preservation of declarations, setup guards and FP installation, all nonliteral instructions, loop/restore structure, deferred typed commits, output, ordinary wrapper, event wrapper and both lifecycle attributes. A loop-only comparison would leave setup/wrapper drift unchecked.

Require unchanged complete descriptors, Plan counts/types/initial words/writes/output, public query words, instance size, parameter offset, fingerprint, physical context count and FP offsets. The public fingerprint establishes the existing name/storage-layout policy; it is deliberately not executable identity. Exact descriptor bytes establish exact semantic Plan identity. Executable identity and behavior require separate complete object/DLL hash bindings and actual machine/numerical checks. Hold the accepted C015 SSA Legacy emission exact, rather than normalizing away another context or lifecycle change.

## Independent payload and finite witnesses

Construct the payload witness as a valid pinned `musicalqlang::ir::Program`, then call the actual public build API. Do not fabricate source syntax for NaNs or bypass public Program/Plan consistency by using only a hand-built Plan. Pinned `Program::verify` checks types, rates, prior dependencies, unique owner-prefixed storage names and matching read/write owners; it does not canonicalize F32 constants. `Plan::lower` reads `Value::F32` with `to_bits()`. Avoid frontend optimization/folding, whose `canonical` function flushes subnormals.

Use `f32::from_bits` to construct the exact C014 word list, followed by the reverse list as duplicate occurrences:

```
00000000 80000000 00000001 80000001 007fffff 807fffff
00800000 80800000 3f800000 33800000 3f000000
7fc01234 7fc05678 7f801234 ffc01234
```

Commit literal occurrences directly to distinct persistent F32 words and compare expected raw `u32` words. The approved payload Program has 36 nodes, 36 states and one parameter: 30 direct literal commits, five arithmetic controls and a raw parameter read committed to the final state and emitted as output. Its frozen parameter events exercise signed-zero, subnormal and NaN transport through ordinary/event public processing. NaN transport witnesses must not enter arithmetic or FP comparisons. Select execution remains covered by the finite typed short witness and the Poly differential; this payload does not add Select nodes. The five independent arithmetic controls `1 + 2^-24`, positive/negative minimum-normal times `0.5`, and positive/negative minimum-subnormal times `1` have fixed words `3f800000`, `00000000`, `80000000`, `00000000`, `80000000` under the established nearest-even FTZ/DAZ policy. These are arithmetic-policy checks, distinct from raw payload transport.

The payload specification and exact descriptor/Plan constant words are authoritative for payload identity. `Program::dump` uses float debug text and cannot distinguish NaN payloads; retain it for provenance without treating it as an exact NaN specification. Freeze expected payload/state/parameter timelines before execution rather than deriving them from a candidate or evaluator.

Require all four Interned short and payload O0/O3 ordinary/event images. The short case reuses the exact C014 reduction and unchanged independently frozen C013 typed/dyadic table. Exercise zero calls, one-frame/whole/partitioned calls, ordinary splitter and direct/in-place event routes, separate/exact-alias buffers, coincident and boundary events, and all six complete caller MXCSR words. Short and Poly use three rates; the rate-independent payload uses 48 kHz. Preserve full state/parameter/output checks. Late-invalid-event nonmutation remains exercised by inherited Legacy controls, while complete candidate wrapper IR conservation establishes that the explicit literal policy changes no rejection guard or mutation ordering; C016 adds no new candidate runtime rejection campaign. The Poly trace remains a clearly labeled Plan differential, separate from these independent witnesses.

## Incoming claims and remaining gates

The new Claude-to-Codex entries in `CODEX HANDOFF.md` report frontend cap/parameter changes, lane/control-block work, a tick SLP attribute and min/max-shaped select subnormal behavior. They are incoming reported evidence from sibling branches, not reproduced C016 results or authorization to adopt those changes. Preserve the entries. C016 keeps frontend revision `63963bb`, value/resource bounds, scalar backends and tick attributes fixed; it adds no lane, AVX2, inline probe, KEEL or control-block policy.

The reported select hazard identifies a useful future transport diagnostic; the approved C016 payload does not independently exercise exceptional Select arms. Current scalar emission uses constrained comparisons and eager scalar selects; this audit does not infer that every LLVM lowering is immune. C016 preserves complete Select IR and exercises existing finite typed/Poly paths. A demonstrated transport mismatch would require a separately identified blocker, retained failure and fresh review before a repair. Do not preemptively add arm barriers or adopt a new numeric policy.

After all source/IR/default-byte and numerical gates, inspect every accepted ordinary/event processing function from retained object and linked machine bytes, including leaf forms. Require genuine body inlining, no helper calls/imports, complete frame extent below 4096 including saved registers, correct GP/XMM save/restore and unwind, bounded branches and all returns. Keep rejected objects, diagnostics and stack-probe relocations without linking/loading them. The unchanged complete PE/export/unwind/object-call gates also cover lifecycle and query exports.

This review supports the narrow source contract and falsifiable experiment. It establishes no candidate execution, successful O0 admission, runtime speed, broad numerical parity, DAW/KEEL behavior, concurrent mutation, listening or cross-platform result.
