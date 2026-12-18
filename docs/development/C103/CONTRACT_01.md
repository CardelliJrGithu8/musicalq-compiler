# C103 source/Program/Plan inspection contract

Status: C103_UNEXECUTED_CONTRACT

This contract freezes the observation boundary for [the proposal](PROPOSAL_01.md) and [standalone Rust inspector](program_plan_inspection_01.rs). It is not a producing authorization or a claim that current source has already been compiled for C102/C103.

## Inputs and actual calls

The inspector accepts no arguments and embeds `../../../examples/math_voice.aud` relative to its source file. The reviewed source must remain exactly 692 bytes, SHA256 `a1a77b9665672885d09b80c7988eeab53909bb58e4e8845809c7443b9d74d448`. The external freezer must pin that physical include dependency, inspector source, exact held compiler/frontend rlibs, tools, C102 package and closed-root authority before building. No implementation or expected manifest data is read dynamically by the executable.

The inspector increments `frontend_compile_calls` immediately before its only `musicalqlang::compile(SOURCE, Some("MathVoice"))` call. After success it serializes actual Program fields, increments `plan_lower_calls` immediately before its only `Plan::lower(&program)` call, and reports that actual Plan. It does not call compiler `compile()` as a second frontend pass. `Plan::lower` retains the normal Program, voice, completion and Plan checks. `persistent_types()` is used for its existing checked type view; it is not a second lowering. The frontend's existing worker thread and any internal implementation work do not become a claim of zero compiler activity.

No emitter, descriptor builder, explicit folding pass, reference evaluator, host, audio callback, model or benchmark is invoked. Zero counters concern those absent operations, not the source compiler work above, and not the external Rust/link build process.

## Output schema

One UTF-8 JSON line is written to stdout on a completed success or handled error. No JSON library/dependency is introduced. `diagnostics::quoted` is crate-private, so actual names/errors use the same small local string-escaping routine already qualified in the C101 harness: quotes, backslashes and controls are escaped; ordinary Unicode is retained. Raw scalar words are lowercase `0x` plus exactly eight hexadecimal digits, never formatted floats.

Top-level keys are:

- `schema: "musicalqcompiler.program-plan-inspection"`, `version: 1`, `kind: "inspection"`.
- `status`, `stage`, `error`: successful reporting is `C103_PROGRAM_PLAN_INSPECTION_REPORTED`, `complete`, null. Failure is `C103_PROGRAM_PLAN_INSPECTION_FAILED`, the actual failed stage and message.
- `source: {path: "examples/math_voice.aud", embedded: true, utf8_bytes: SOURCE.len()}`, `entry_request: "MathVoice"`, and actual library `language_revision`.
- `program` and `plan`: actual objects on success, null where no result exists. A lowering/report failure retains the serialized successful Program.
- `counters`: `frontend_compile_calls`, `plan_lower_calls`, `emitter_calls`, `descriptor_calls`, `reference_ticks`, `host_calls`, `generated_dsp_executions`, `benchmark_calls`.
- `runtime_admission: false`, `artifact_admission: false`.

Actual Program keys are `name`, `has_input`, `node_count`, `parameter_count`, `parameters`, `state_count`, `states`, `table_count`, `tables`, `delay_count`, `delays`, `delay_write_count`, `completion`, `voice_group_count`, `voice_groups`, `write_count`, `writes`, `output`. Slot rows contain `{index,name,owner,type,initial_word}` in actual declaration order. Table rows contain actual id/name/element count; delay rows actual name/owner/capacity. A completion, if present, reports its five actual binding indices rather than being silently suppressed.

Each group contains actual `name`, `processor`, `notes` index vectors, `shared` indices, `member_count`, `members`, `sum`. Each member contains `{index,owner,states,delays,output,rest}`; `rest` is an actual node index or null. Actual writes contain `{slot,value,owner}` in order.

Actual Plan keys are `name`, `has_input`, `value_count`, `parameter_count`, `parameter_initial_words`, `state_count`, `state_initial_words`, `state_types`, `persistent_types`, `table_count`, `table_element_counts`, `completion`, `write_count`, `writes`, `output`, `context_words`, `fp_mode`. `state_types` retains the actual vector and `persistent_types` is the checked effective view. Writes are ordered `[slot,value]` pairs. The inspector does not manufacture a Plan delay field; delay absence is observed from Program and checked by lowering. FP mode is the existing Plan constant; it is metadata, not an MXCSR execution/restoration test.

## Independent comparison

The later runner must parse with duplicate-key rejection and exact JSON scalar types, including excluding booleans where integer counts/indices/words are required. Preserve raw streams and invocation/result first, enforce the report-size cap before parsing, require a clean bound build postcheck and rehash the inspector immediately before execution. An exit-zero reporting record alone is insufficient.

Compare actual parameter/state rows against the frozen C102 `WORKLOAD_01.json` layouts and default vectors: 17 F32 parameters, 16 states with repeated `[f32,i32,f32,bool]` types, source-default parameter words and `[00000000,00000000,00000000,00000001]` persistent words repeated four times. Full resolved names and order must match. Shared gain belongs to owner `MathVoice.v`; voice note/state owners are `MathVoice.v[k]`. Compare actual Program and Plan names/input/raw initial words/type views/table/completion facts exactly.

For source-defined grouping, require one actual `MathVoice.v` group for processor `MusicalVoice`, four members in order, note indices `[4*k,4*k+1,4*k+2,4*k+3]`, shared index `[16]`, state indices `[4*k,4*k+1,4*k+2,4*k+3]`, no member delays and actual non-null in-bounds rest/output indices. Require actual Program/Plan tables empty, Program delays/delay writes empty, completions null and input false. Actual Program and Plan output/value IDs must agree and be in bounds.

From four declared state fields in four voices, require each persistent slot0 through15 to appear exactly once in Program and Plan commits, with identical ordered slot/value pairs, correct per-slot Program owner and in-bounds value IDs. This is not satisfied by positive counts alone. Report actual node/value/write/context counts and require coherent Program-to-Plan lengths and `context_words == states + values + 2` for completion None. Do not turn historical C009 counts313/331 into a current expected result. No entire expression-DAG semantics or audio correctness claim follows from these shape/identity checks.

Successful counters are exactly one frontend compilation and one Plan lowering, with all six excluded-work counters zero. New primary command totals are one inspector build and one inspection; no CLI/default-report replay, all-target Cargo build or unrelated test execution belongs here.

Exactly three changed-copy metadata controls are predeclared. Start each from a separate copy of the same independently accepted actual JSON record, preserve the changed JSON before checking, and require its named causal refusal. They perform no additional source compilation, lowering or inspector execution.

| Label | Exact changed field | Expected cause |
| --- | --- | --- |
| parameter-name | `program.parameters[0].name`: `MathVoice.v[0].on` to `v[0].on` | `parameter-name` |
| persistent-default-word | `program.states[3].initial_word`: `0x00000001` to `0x3f800000` | `persistent-default-word` |
| commit-coverage | `plan.writes[1][0]`: 1 to the unchanged `plan.writes[0][0]`, 0 | `commit-coverage` |

Only the named field changes in each copy. Validate the old selector value and all unchanged fields, retain a causal verdict alongside every copy, and require exactly three intended refusals. Program name/default comparisons precede generic Program-to-Plan equality; exact Plan commit-slot coverage precedes ordered cross-representation commit comparison. Thus a generic later mismatch cannot accidentally count as the specified control. An exception in JSON handling, a prerequisite fault or the wrong refusal boundary receives no control credit. These controls qualify the independent metadata cross-checker only, not compiler rejection, expression semantics or machine/runtime behavior.

## Failure retention and limits

Unexpected arguments return a failure record and nonzero exit with both actual-call counters zero. A frontend error records one attempted frontend call and no lower call. A lowering error records both attempted calls and the actual successful Program. A checked Plan-report error similarly retains Program and both counters. Panics, output failures, malformed/truncated JSON, capture/Job/cleanup errors or missing records are infrastructure failures, with no source admission or fabricated completed counts; external raw prefix/result evidence must remain intact. No retry or ignored mismatch grants acceptance.

The final runner must pin two complete command arrays and environments before launch, perform fresh ordinary-usage/source/resource checks per phase, and preserve source/library/C102 history. Proposed ceilings are 180 seconds per primary command plus5 seconds cleanup, 2 MiB combined stdout/stderr, and1 MiB inspection JSON before parsing, under inherited bounded Job/RAM/commit rules. New pools are64 MiB build plus16 MiB output plus16 MiB temporary, additive to all old holds including C102 metadata. Proposed required C is103,254,955,965 bytes; D at least4 GiB; no percentage floor. Exact captured process/file inventories, source/freeze hashes and cleanup proofs remain actual-data review obligations.

This source was authored by the machine-admission agent and awaits Root's independent review. Prior compiler/VM/numerical-harness authorship does not self-certify those implementations. The standalone harness exposes actual library observations without an expected-data oracle. Acceptance of this contract cannot establish source audio correctness, an emitted artifact, post-backend helpers/stack, machine/image or runtime qualification, benchmark results, musical representativeness, or an additional Legacy18 cell.
