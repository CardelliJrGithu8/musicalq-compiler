# C101 numerical-policy source review

Status: C101_POLICY_SOURCE_ACCEPTED

Findings: none unresolved after the pre-freeze fold-field clarification.

| Current source | Bytes | SHA256 |
| --- | ---: | --- |
| src/numerics.rs | 2,995 | `a03ebb18a8023bacdc95e37950ab2cf1f2a6a85bb565f868bff9c8cadd010102` |
| src/lib.rs | 3,817 | `0a34eacefa468491980d3e1950cdd4fa135f5d51dc2d5c8751bb5804a7c30201` |
| src/main.rs | 14,711 | `1fe5443faf4c1895b35df8d0ae6658ad9f08e43136cb9c4e2d7746b8ae8d0ebb` |

This is independent source review of Root's implementation by the proposal/C100-harness author, not independent certification of that harness or runtime arithmetic. Only plain source/JSON/byte/hash inspection was performed. No Rust compiler, tests, CLI, source guard, project import/function, model, emitter or DSP ran. Source acceptance is not build, execution or numerical qualification.

BEFORE_SOURCE_01.json is exactly b8f34f1cab0804e4dbb6cce2ae93d05c53eb2d3bde788614275d27ec79007cc0. Its two preserved source-before aliases physically match the original lib cc01b7314b9b00954430d87f56257bed3cf4ac8aebf00592c996ed2a9d1a3915 /3,798 bytes and main0a92c7d00416af0ef75ff88c7a4f2b5fc6a6459e2f36b23eec36655ea94d44ec /14,249 bytes. Exact byte inverses prove lib changes only pub mod numerics, and main changes only the early numerical-policy branch and one appended help line; original lib CRLF and main LF remain intact. Old command/parser/error bodies are unchanged. Source namespaces observed are src32/tests62/examples16. No old full source guard was called against the changed epoch.

NumericalPolicy is an immutable singleton with private construction state. Its deterministic report/getters reuse FP_MODE, LANGUAGE_REVISION and the existing quoted helper, use only formatting/integer masks and introduce no dependency, IO, host/FP probe, policy selector or arithmetic evaluation. Source-only reconstruction of the concat/format literal produces a valid 1,637-byte JSON object with fourteen top-level fields. This checks static format/field composition, not a compiled Rust result. The schema/policy versions and fixed policy ID are separate; language_revision binds the actual declared pin. Metadata explicitly separates target description, internal/reference scope, raw transport versus arithmetic NaN-class equivalence, wrapping signed I32/runtime ToF32 and report/certificate/cache/runtime limits. It changes no existing descriptor, emitter or artifact identity.

The initial generic compiler_owned_constant_folding_adopted name could incorrectly suggest LLVM backend optimization is absent. Root preserved the exact2,999-byte997ba91556f68056e697353d7a625608838bf0c6b48dc5bb2d7782c611ce77d6 candidate as artifacts/development-C101/source-review-before/numerics-before-fold-field-precision.rs. The final direct_frontend_fold_apis_in_policy:false and explicit_frontend_fold_pass_adopted:false names clearly scope the limitation to direct frontend APIs/pass adoption. Reversing only the two key substitutions reproduces that exact predecessor. C100 supplies no permission to repair/adopt those dependency APIs or claim worker-mode inheritance; its finite counterexamples remain relevant limitations.

The new command precedes source-path parsing. With no extra argument it emits library JSON plus one newline and returns success; any extra argument rejects through the unchanged legacy human error path before source IO. All old help lines remain exact, with one truthful additional line. No default source compilation, backend selection, public ABI, lifecycle or diagnostic-envelope behavior is changed. Real output/exit/FP-preservation observations remain for the separately reviewed harness/runner and fresh execution gates.
