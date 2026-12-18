# C097 CLI and diagnostic-test source review

Status: C097_CLI_TEST_SOURCE_ACCEPTED

Findings: none requiring correction. This accepts the reviewed source interface and proposed test logic; no build, test, CLI command or generated DSP has executed in this review.

| Reviewed authority | Bytes | SHA-256 |
|---|---:|---|
| src/main.rs |11,968|`e5eb87fd79eb8f7a50a2f964626fdd34ca04d269f4109704338f751e76f8f2b3`|
| tests/c097_diagnostics.rs |7,579|`2ab988cccd043d825917e348478427365b89ab61368b9be962eb31e764e3a523`|
| docs/development/C097/CONTRACT_01.md |6,236|`9bcb226761346b4972d4496a48b014f88c482e62556d672b556954dd7ccb697e`|
| Root CORE_SOURCE_REVIEW_01.md |3,565|`63a45b213a0f4922121437f4204bd305784a18b3cf65b66ee5e40ed9da44cd30`|

The coupled core remains diagnostics.rs `41c4858cce0ad36a27ce2752d5fc16c0743600c6e412c0defc1924e960077dff`, lib.rs `50d6b1726c4f6c23c2bff06cf05380d21dc082ffcd04bc4f49d22072d7a99eb0` and plan.rs `9390620a08690707f4ee6a4ea7724fff7cce3920062dbff084e073519b72d689`. These are interface bindings to root's separate core acceptance, not an independent certification by this reviewer, who authored those three files.

## CLI compatibility and scope

The complete main.rs delta was compared with H97/source-before/src/main.rs. The new Legacy(String)/Structured(Diagnostic) enum preserves existing string conversions and `error: {message}` plus exit1. Existing unknown-command/flag conversions retain their exact text. Old argument validation and file-I/O ordering stay in place when the new option is absent. Help has the explicitly permitted additional format line.

Both human and JSON values are restricted to `check`; invalid format, non-check use, argument/options and file-I/O failures remain legacy human errors as the contract declares. Only the accepted JSON check branch calls compile_diagnostic. It uses the actual supplied path, writes the shared successful envelope once to stdout, then returns before normal artifact build/render work. A typed compilation failure propagates to main, which writes the shared error envelope once to stderr and exits1; it does not add a human prefix or second line. execute itself neither exits nor duplicates the serializer. Human/default checks retain the existing compiler entry point and success text. Public-build and other command code remains unchanged outside typed legacy adaptation; this review does not authorize executing those paths.

## Five library-only test methods

Source inventory confirms exactly these methods:

- legacy_and_frontend_diagnostics_agree: valid/selected-entry compatibility, syntax/entry/undefined-name failures, raw frontend fields and exact legacy rendering.
- delay_diagnostics_select_use_and_declaration: actual tapped and write-only Programs, legacy compile/direct Plan refusal, specific lowering fields and related declaration.
- lowering_precedence_and_unavailable_spans_are_preserved: direct typed Plan invalid-output and invalid-table errors before delay, null/empty unavailable locations, and frontend failure before lowering.
- frontend_spans_use_utf8_bytes_with_lf_crlf_and_tabs: real source byte offsets after non-ASCII comment text, both newline conventions and tabs, plus literal offending-token slices.
- json_escapes_and_check_envelopes_are_deterministic: exact schema/key values, repeated serialization, optional diagnostic envelope and quote/backslash/C0/UTF-8 escaping.

The Tap expectation is not a whole call-expression span: pinned frontend syntax.rs841-843 uses the callee token span, and frontend.rs364 passes it to Op::Tap. Thus the test's three-byte `tap` slice is correct for this fixture. frontend.rs1586-1590 preserves the Delay field span; its literal slice is `history`, while the related message uses the actual qualified Delay name. Write-only fallback uses actual delay-write metadata. These are source-derived checks, not fabricated offsets or formatted-message category matching.

The six printed machine-readable markers are C097_JSON_FRONTEND, C097_JSON_DELAY, C097_JSON_UNLOCATED, C097_JSON_ESCAPE, C097_JSON_ESCAPE_ENVELOPE and C097_JSON_SUCCESS. An independent stdlib JSON parse of the static expected escape literal recovered its declared path, Unicode and control characters and related spans. Actual emitted marker bytes still require independent parsing after the tests run; this static check grants no test-pass credit. The suite contains no tool/subprocess launch, emitter, linker, host load or test-artifact write; real check-CLI invocation/capture remains the separately reviewed root execution plan's obligation.

## Limits and independence

Native authored the CLI/tests; this reviewer authored the diagnostic core and earlier C090/C095/C096 work. The review is independent of CLI/test authorship and explicitly not independent core verification. Root's core review and later integrated source/build/test admission retain their separate roles. Read-only source, stdlib diff/hash/JSON and pinned frontend passages were used. No project import/function, parser execution, compiler/build/test command, model, native host, generated DSP or old guard against changed source was run. Only this new review file was written. Stable candidates must be re-reviewed if changed; no unresolved source finding remains for the exact identities above.
