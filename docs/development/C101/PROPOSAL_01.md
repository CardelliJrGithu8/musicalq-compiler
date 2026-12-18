# C101 proposed numerical-policy report

Status: PROPOSAL_NOT_IMPLEMENTED_OR_EXECUTION_ADMITTED

Add a versioned library description of the current numerical policy and the source-agnostic command `audioc numerical-policy`. This reports existing behavior; it changes no arithmetic, frontend pin, backend selection, ABI, descriptor/certificate or default. C100 does not justify repairing or adopting unused direct dependency folding APIs.

## Small API and schema

Propose new src/numerics.rs with numerics::policy() -> NumericalPolicy and NumericalPolicy::json() -> String, plus small immutable policy_id(), policy_version() and fp_mode() getters. Add only its pub mod declaration to lib.rs and an early no-source branch to main.rs. Reuse plan::FP_MODE and diagnostics::quoted; no dependency, public arbitrary target/policy builder, relaxation selector or JSON framework is needed.

The report is deterministic metadata: no source parse, floating calculation, clock, environment/path lookup, CPUID/MXCSR probe or tool discovery. Schema version and numerical policy version are distinct. Freeze final field spelling/order and literal expected bytes before implementation qualification. A proposed payload is:

```json
{
  "schema": "musicalqcompiler.numerical-policy",
  "version": 1,
  "policy_id": "musicalq.scalar.windows-x64-sse2",
  "policy_version": 1,
  "target": {
    "triple": "x86_64-pc-windows-msvc",
    "baseline_isa": "sse2",
    "description_only": true,
    "host_capability_probe": false
  },
  "scope": [
    "verified-scalar-plan",
    "internal-generated-kernels",
    "guarded-reference-evaluator"
  ],
  "floating_point": {
    "format": "binary32",
    "mxcsr": 40896,
    "rounding": "nearest-ties-even",
    "exceptions": "masked",
    "ftz": true,
    "daz": true,
    "caller_restore": "entire-mxcsr-on-normal-return",
    "arithmetic_equivalence": "exact-non-nan-bits-or-both-nan",
    "reassociation": false,
    "fma_contraction": false,
    "reciprocal_approximation": false
  },
  "transport": {
    "f32_negation": "sign-bit-xor",
    "selection": "eager-operands-exact-selected-word",
    "state_defaults_and_commits": "raw-u32",
    "bool": "canonical-0-or-1"
  },
  "integers": {
    "width": 32,
    "neg_add_sub_mul": "wrapping-modulo-2^32",
    "ordering": "signed",
    "to_f32": "signed-nearest-ties-even-inside-policy-fp-window"
  },
  "comparisons": {
    "f32_eq_lt_le_gt_ge": "ordered",
    "f32_ne": "unordered-or-not-equal",
    "daz_operands": "subnormals-compared-as-signed-zero"
  },
  "compiler_boundaries": {
    "program_to_plan_initializers": "raw-u32-transport",
    "direct_dependency_folders_in_policy": false,
    "compiler_owned_constant_folding_adopted": false,
    "frontend_worker_mxcsr_inheritance": "not-established"
  },
  "identity": {
    "artifact_certificate": false,
    "full_cache_key": false,
    "changes_existing_identity_bytes": false
  },
  "evidence_limits": {
    "report_only": true,
    "all_program_numerical_equivalence_proven": false,
    "runtime_qualification_added": false,
    "generated_dsp_execution_required": false
  }
}
```

The target describes the supported compiler contract; it does not inspect the current machine or qualify another platform. Full caller restoration is scoped to compiler-owned normal internal processing returns and guarded reference ticks. Hardware-fault recovery, pinned/foreign aud_* behavior and public host ownership/lifecycle remain separate. Compiler-owned public bodies reuse relevant mechanisms, but the report grants no general public-host/all-ABI authority.

Arithmetic NaN-class equivalence is not canonical payload production. Constants, state/default/reset/commit transport, sign-bit negation and selected arms retain exact words, including zeros/subnormals/NaN payloads. Eager selection supplies both source/Plan arms; do not promise LLVM retains dead pure Bool instructions. Integers remain typed signed32-bit values with wrapping neg/add/sub/mul and signed conversion, not float reinterpretation. No new integer division/remainder/shifts/bitwise or Bool-numeric conversion is introduced.

Policy ID/version must remain separate from Plan descriptor, public fingerprint, executable hash, artifact certificate and complete cache key. Do not incidentally append it to any old identity/metadata. A future cache must bind all required identities/options, and a future semantic policy change needs explicit version/adoption review.

## Real CLI behavior

Handle numerical-policy before the common source-path requirement. It accepts no positional source or flags. Success is exact library JSON plus one newline on stdout, empty stderr, exit0. Any extra argument, including SOURCE.aud or --backend/--processor/--diagnostics/--analysis, rejects through the existing human error convention, empty stdout, exit1, before source/filesystem access. One early branch and an argument-exhaustion check suffice; no second parser, compile, lowering, emitter, external compiler, generated code or host path belongs here.

Existing check/inspect/analyze/build/render behavior and error precedence stay unchanged. Help may append one accurate new-command line while preserving old lines; do not claim whole-help byte equality after that intentional addition. A new diagnostic family/JSON failure envelope is unnecessary for this command.

## Source basis and C100 limits

ARCHITECTURE.md:9-13 defines source-order scalar operations, FP_MODE9fc0, full normal-return restoration, transport versus arithmetic NaNs, wrapping signed integers and eager select. Its internal ABI:31-43 separates ownership and canonical identity. Relevant implementation anchors are:

- plan.rs:10; reference.rs:15-29/47-94/99-133: policy constant, guard, raw transport, wrapping arithmetic, signed conversion and equivalence.
- llvm.rs:53-58/135/199-215/305/335-352: FP window, strict constrained arithmetic/conversion and ordered/unordered predicates; native.rs:150-167/254-286/307-324: corresponding conversion/select/FP mechanics.
- module.rs:71-86: existing identity versions/header; lib.rs:29-39: normal frontend compile and Plan lowering.
- Pinned frontend55551872c837bba9b8aef4390ea86ed459f607aa ir.rs:341-352/769-794: direct folder casts; module_f32:989 onward: its existing guard. Frontend lib.rs:70-88 uses a worker whose MXCSR/inheritance is unobserved.

The production facade does not add an explicit direct fold_node/fold_constants optimization pass. Internal frontend semantic uses are distinct from a newly adopted compiler pass; do not imply those uses are absent.

C100 completes144 observations with50 affected observations/66 causes, infrastructure0/skipped0. Each direct folder has8 directed-word differences and25 caller precision-status changes. Its36 source/Plan observations and36 guarded reference ticks have no differences. This characterizes finite normal-I32 boundaries on held artifacts, not arbitrary-Program folding, Rust-language violation, worker-mode inheritance or subnormal/NaN arithmetic proof. Retain the counterexamples and keep direct folders outside any new compiler pass until separately qualified.

## Focused qualification, after reviewed source epoch

1. Independently freeze a literal JSON expectation from the source anchors and check exact library bytes/schema types/key set/values. Assert fp_mode() equals actual FP_MODE and independently the intended0x9fc0 literal. At most six metadata-only reads under C100's caller words can check report determinism/full caller-word preservation; this is not a repeat of its144 numerical observations.
2. The real CLI must equal the library JSON. Three meaningful refusals suffice: a nonexistent source-looking operand, --backend native, and an unknown flag; retain raw streams before assertions and reject before file access/output creation. Compare one unchanged default dependency command and one check/error command against exact existing source-bound retained streams. Expected scope is one selected harness plus roughly six real CLI commands; freeze exact commands/messages before capture.
3. Keep emitter/descriptor/frontend sources byte-identical. One small pure-API compatibility check may compare an exact old descriptor/whole LLVM IR baseline only if its source/options are actually provisioned; otherwise report that limit. Do not invent a baseline, emit/link DSP or repeat old matrices/all examples. Narrow source preservation and selected byte comparisons have different scopes.
4. Compile only the current library, CLI and selected test/harness using admitted held frontend/dependency libraries, explicit direct-rustc environment/linker/macros and fresh outputs. Reuse qualified bounded-command controls; no Cargo all-target rebuild, old host/model campaign or C100 characterization replay is needed.

Root must first seal C100 and preserve exact before-source lib/main aliases; this proposal does not consume an unpublished final seal. Current namespaces are frontend14/examples16/src31/tests62. numerics.rs adds src32; an optional new integration target separately adds tests63. Source guards need a reviewed successor epoch, never a retargeted old wrapper.

A preliminary allowance forecast is 256MiB build/16MiB output/32MiB temporary, retaining all old holds; it is not an approved policy or eligibility claim. Root should adjust it from actual library/executable/PDB outputs and retain inherited Git, memory/commit, containment, time/capture, free-C/D and source/history gates. Fresh actual ordinary permission/reset within300 seconds is required without a percentage floor. Compiler/report string allocation is not DSP allocation or realtime admission.

## Decisions and limits

Confirm the proposed policy_id and string fields in the final contract; do not broaden this into target selection or policy relaxation. Existing eighteen selected finite runtime profiles and zero complete Legacy18 cells remain unchanged. This proposal implements and executes nothing. The proposer authored C100's harness and earlier processing core; this is not independent qualification of those components. Root's literal review and separate source/process reviews retain their scopes.

## Exact inspected snapshot

| File | Bytes | SHA256 |
| --- | ---: | --- |
| ARCHITECTURE.md | 36,435 | `fb2cff225b702e351d42905fb8a07a284121b2e439d2f5d6ee2dee0019cfbcf3` |
| src/lib.rs | 3,798 | `cc01b7314b9b00954430d87f56257bed3cf4ac8aebf00592c996ed2a9d1a3915` |
| src/main.rs | 14,249 | `0a92c7d00416af0ef75ff88c7a4f2b5fc6a6459e2f36b23eec36655ea94d44ec` |
| src/plan.rs | 15,725 | `9390620a08690707f4ee6a4ea7724fff7cce3920062dbff084e073519b72d689` |
| src/reference.rs | 6,550 | `60b5c5b3965ff7e391c1503052c3de816353afb1d04356518910d0b25c427fd3` |
| src/llvm.rs | 22,748 | `c18951d98669efdfbdebe063be6a72e0aef4bcd0c56d8bbc5e1ec118b9a9d324` |
| src/native.rs | 40,820 | `d2ebedda0c7dec66ecf124bdbc64a568ec67aa9357adf03f55970ea123956b3c` |
| src/module.rs | 6,123 | `b693167240fabb858ea09ea160763df0d00b205636a5211f7d375c3f1d5b6f0d` |
| docs/development/C100/RESULTS_01.md | 4,230 | `c21549e5b73c10ca739d886412dcb16fc27a7d86d029f86a081eeb51ec4cba17` |
| docs/development/C100/CONTRACT_01.md | 9,942 | `8c9457431db04e3de34ccb13a8dc0ee7f968ca1266e14d21d87e1d1b2c7a69eb` |
| .tools/cargo/git/checkouts/completion-v001-03-8ae31609c061a819/5555187/src/ir.rs | 37,371 | `85fbffe88d05aa23ed0e7304a80eb8d627a59c7ee755bce0913ff08404c93c45` |
| .tools/cargo/git/checkouts/completion-v001-03-8ae31609c061a819/5555187/src/lib.rs | 2,530 | `a35d60a90796e21fbbb3f954edc797776f560d332ed9b0458d6a3a8b61d91016` |
