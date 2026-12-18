# C100 bounded numerical-boundary characterization

Status: SCIENTIFIC_CONTRACT_NOT_EXECUTED

This contract freezes a characterization of the exact admitted compiler/frontend/reference artifacts before execution. It implements no numerical semantic change, modifies no production source or pinned dependency, and grants no DSP/runtime permission. The standalone source is `docs/development/C100/numerical_characterization_01.rs`; Root independently reviews and admits it and the separate runner before compiling or executing the harness.

## Hypothesis and authority

Candidate compiler-boundary invariant: selected known I32→F32 folding, source initialization/Plan transport and the existing guarded reference tick produce the predeclared nearest-even words while preserving the complete installed caller MXCSR. This is an explicit candidate invariant for a future compiler-owned numerical policy, not a claim that unguarded Rust casts promise arbitrary changes of the floating-point environment or preserve exception flags.

The Rust Reference specifies integer-to-float nearest-ties-even numeric casting: https://doc.rust-lang.org/reference/expressions/operator-expr.html#numeric-cast . LLVM22.1 documents default floating-point environment assumptions and constrained operations: https://releases.llvm.org/22.1.0/docs/LangRef.html#constrained-floating-point-intrinsics . A result under this harness's changed rounding environment characterizes the installed artifacts; a difference alone does not establish a Rust-language violation or pinned-frontend defect. No dependency patch or semantic correction is authorized by this contract.

Existing guards are acknowledged. `src/reference.rs:15` installs FP_MODE0x9fc0 and restores the previous word through Drop; `Evaluator::tick` enters it and uses `cvtsi2ss`. The pinned frontend revision55551872c837bba9b8aef4390ea86ed459f607aa has guarded binary arithmetic in `src/ir.rs:989`, but `fold_node` at349 and `Program::fold_constants` at791 use a Rust `v as f32` for known integer conversions. The current LLVM emitter uses constrained sitofp with round.dynamic/fpexcept.strict. Existing `tests/typed_state.rs` covers runtime conversion and owns the independent integer-only word construction; this campaign does not replay its generated-object matrix.

The pinned frontend compile entry uses a16MiB worker thread. Installing a caller word does not prove what MXCSR the worker receives on Windows. Source records measure only the invoking thread before/after and the returned Program/Plan facts; worker MXCSR is explicitly null/unobserved. A source-pipeline difference may require a separately reviewed localization step, not an assumption about inheritance.

## Frozen vectors and expected words

All words below are hexadecimal u32 literals. Expected values come from this manual table. The copied integer-only nearest-even algorithm from `tests/typed_state.rs:61` checks the six nearest literals before observations; it does not generate their expected values with an FP conversion or reference evaluator.

| Input i32 | nearest-even | toward-negative | toward-positive | toward-zero |
| ---: | --- | --- | --- | --- |
| 16777217 | 4b800000 | 4b800000 | 4b800001 | 4b800000 |
| 16777219 | 4b800002 | 4b800001 | 4b800002 | 4b800001 |
| -16777217 | cb800000 | cb800001 | cb800000 | cb800000 |
| -16777219 | cb800002 | cb800002 | cb800001 | cb800001 |
| 2147483647 | 4f000000 | 4effffff | 4f000000 | 4effffff |
| -2147483648 | cf000000 | cf000000 | cf000000 | cf000000 |

Each vector is observed in exactly six caller modes, in this order:1f80,9fc0,3f80,5f80,7f80,9fe5. The latter includes pre-existing sticky status bits. All masks remain enabled; unmasked traps are outside scope. The directed table is a counterfactual discriminator: matching a distinct directed word is recorded, not used to relax the nearest-even candidate. Exact MIN is an exact-representation control. These I32 conversions yield finite normal floats; toggling DAZ/FTZ here does not qualify subnormal arithmetic, NaN behavior, general exceptional values or broader numerical equivalence.

## Source fixture and exact work

For each vector the fixed source declares three state slots: an I32 literal integer, the corresponding decimal F32 literal known, and F32 folded initialized to0.0. Its process carries the first two slots, writes `to_f32(integer-literal)` to folded, and outputs `to_f32(integer-state)`. Declaration initializers remain literals/signed literals, never a call expression; the pinned grammar rejects call initializers. Plan lowering copies initializer bits rather than converting their numeric type.

For each of the36 vector/mode pairs, in order:

1. One public frontend `fold_node(ToF32(0), [known I32])`, with the input passed through black_box. Record result type and actual F32 word.
2. One source compile→Plan::lower boundary. Record source bytes, Program initializer words and Plan initializer words. Require Program words `[i32-raw, nearest-F32, 0]` and exact Program→Plan transport as a candidate invariant. The raw constant write and state-derived output must retain their ToF32 operations; this prevents pretending an already substituted path was tested.
3. One `Program::fold_constants` on a fresh clone of that returned Program. Record changed-node count and actual constant-write F32 word; require real folding and retention of the dynamic State→ToF32 output. Record unchanged declaration initializer bits. No second Plan lowering or descriptor API is added.
4. One existing `Evaluator::tick` on the raw Plan and a fresh evaluator. Its output must be the manual nearest word and resulting state `[i32-raw, nearest-F32, nearest-F32]`. This is a Rust reference call, not execution of generated DSP.

A complete run therefore has144 observation rows:36fold_node,36source_pipeline,36fold_constants and36reference_tick. It performs36 source compile calls,36 Plan lower calls and108 selected fold/reference operations. The six integer-oracle preflight checks are not numerical observation rows. No optional mode/vector expansion, object compilation, linker/load/host campaign, emitted DSP, existing model matrix or independent backend rebuild is allowed. The source/programs are small, calls are sequential, and the worker's allocated stack remains the existing16MiB bound.

## Capture, failures and output

The harness is a no-argument executable. It writes only JSONL to stdout and a final lowercase `kind:"summary"` row; normal completion has145 rows. Every observation captures the installed before word, after word before formatting, XOR-changed bits, newly raised status bits, and outer before/after cleanup words. Each measured operation is enclosed by an owned RAII caller-mode guard. Output formatting and integer word comparisons occur after restoration. Panic unwinding must be enabled in the admitted Rust compile so the guard can restore the outer word even on a Rust panic.

An installed-before word different from the requested mode is a prerequisite/infrastructure failure. An API error/panic or failed outer cleanup is also infrastructure failure; multiple such causes within one observation count once. A numerical word/kind difference, initializer difference, missing real fold/dynamic conversion, or changed caller word after an otherwise completed operation is a characterization discrepancy. All such observations are retained and the loop continues. No first-difference assert, mode whitelist adjustment or expected-value tuning is allowed.

If source compilation/lowering is unavailable, the fold_constants/reference rows explicitly record not executed, null actual/mode facts and a prerequisite reason. Their attempted-call counters stay zero; skipped work is not numerical credit. Panic/API text is escaped and bounded. Capture records retain actual condition details, not a substitute expected oracle result. Existing FP guards are not replaced or disabled.

Numerical discrepancies alone produce status C100_CHARACTERIZATION_COMPLETE_WITH_DIFFERENCES and exit0; zero discrepancies produce C100_CHARACTERIZATION_COMPLETE_NO_DIFFERENCES and exit0. Infrastructure errors or skipped prerequisites produce C100_HARNESS_INFRASTRUCTURE_FAILURE and exit1. The summary reports actual API counters, observation/discrepancy/error/skipped counts, and false generated-DSP/runtime authority. No observed outcome is claimed in this source contract.

Root's separate runner provides the actual outer time, Job, capture, resource, source, usage and fresh-output controls. Proposed new pools are128MiBbuild/32MiBoutput/32MiBtemp, additional201,326,592 bytes, required C102,951,917,501 with D4GiB and inherited holds/caps/no-percentage-floor unchanged. Harness stdout remains subject to the frozen2MiB capture;144 bounded records and summary are the declared maximum successful output, not a streaming or unbounded logger design.

## Authorship and preservation

The author previously authored the processing core and C099 runner; those source-effect results are not an oracle here. Root independently reviews this new harness and contract. The author independently reviews Root's new runner/metadata producer and their bindings; no self-certification of either role is intended.

The exact source copy before the installed-mode prerequisite fix is retained under `artifacts/development-C100/source-review-before/numerical_characterization-before-preflight-fix.rs`, SHA87ebfa2dbc36e3683dd29e57c37066e28f9551d6d986268e5dd556b8f9d5fd1b. An earlier unexecuted descriptor-containing draft is preserved by inverse reconstruction of the author's exact source-only delta as `numerical_characterization-with-descriptor-draft.rs`, SHA2073870ebdc90cefa517309fc747be677362df053be6e15fdbea99b1f8e00715. It is a source-history reconstruction, not captured execution evidence. The current scope omits descriptor calls/claims altogether. No C099 closed file or production source is edited.
