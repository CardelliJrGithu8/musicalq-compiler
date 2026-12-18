# C097 structured check diagnostics

Status: IMPLEMENTATION_CONTRACT_NOT_QUALIFICATION

Implement an additive source-aware diagnostic API and opt-in JSON for the existing `audioc check SOURCE.aud` path. Preserve the pinned frontend, language syntax, numerical semantics, emitted/runtime interfaces, legacy `compile`/`Plan::lower` APIs and default human diagnostic/status text. Existing help may document the new option. No new dependency, code comment/docstring, parser, module loader or backend is required.

## Diagnostic and lowering boundary

Add `diagnostics::Diagnostic` with stable `code`, error severity, truthful phase, owned source path/message, optional actual half-open byte span, and related labeled spans. Add `compile_diagnostic(source, entry, source_path) -> Result<Plan, Diagnostic>` while retaining `compile(source, entry) -> Result<Plan, String>` and its exact legacy renderer. Both use the same pinned `musicalqlang::compile` path, including its16 MiB worker stack. No message parsing or earlier duplicate semantic preflight may manufacture a code/phase/location.

Use stable code `MQC-F0001` and phase `frontend` for the existing combined frontend Error; its API does not distinguish syntax from semantic analysis. Preserve the actual Error span/message. Use `MQC-L0001` and phase `lowering` for the current unsupported-delay refusal. Emit this typed error at the same existing branch after table/Program/voice/completion validation. Prefer the actual first Tap use span and matching Delay declaration as a related location. If no Tap exists, use an actual relevant write/declaration and omit unavailable relations. Untyped remaining lowering errors may use `MQC-L0000`, phase `lowering`, null primary and no invented related cause. Preserve every existing legacy error string and precedence.

Use one internal typed lowering path with legacy adapters; do not migrate backend-wide Result types. The additive `Plan::lower_diagnostic(program, source_path)` exposes that same checked path to Program clients while `Plan::lower` keeps its String result. Diagnostic JSON must be deterministic and correctly escape messages/paths/control characters while retaining UTF-8 byte spans. Provide a standalone `Diagnostic::json()` and shared `diagnostics::check_json(Option<&Diagnostic>)` envelope helper rather than a second serializer in the CLI. Diagnostic fields are code, severity, phase, source_path, message, primary `{start,end}` or null, and related `{message,span}` entries in the same source. Core and CLI authors must agree the final names/shape before integration; record any small adjustment here before source freeze.

## CLI boundary

Extend the current parser with `--diagnostics human|json`, restricted to `check`. Default behavior stays human. The check JSON envelope is `{"schema":"musicalqcompiler.diagnostics","version":1,"ok":true|false,"diagnostics":[...]}`. Successful JSON check writes one envelope to stdout and exits0; a source/lowering diagnostic writes one envelope to stderr and exits1, without an extra human `error:` line. No emitted-artifact directory is created.

Argument/option/I/O failures outside this selected compilation path retain legacy human errors and are explicitly outside structured coverage. A small CLI error enum with legacy/structured variants and conversions can preserve the existing main error boundary. Public-build and other commands keep their current compilation/rendering paths. Never call parser/lower directly outside the pinned frontend worker or infer diagnostic categories from rendered messages.

## Meaningful verification

Test real valid source/check output, frontend failures with actual spans, the existing unsupported-delay use and related declaration, exact legacy API/default CLI compatibility and error precedence. Include LF/CRLF, tabs, non-ASCII text before an error, JSON escaping and unavailable-span/related cases. Use canonical existing fixtures and raw invocation/status/stdout/stderr; parse actual JSON with an independent standard parser. Preserve failures and correct causes. A serializer-only or mirrored message-matching test is insufficient.

The intended execution is compiler build plus selected library/real check-CLI tests only. No generated DSP, host/DLL loading, audio rendering, LLVM object/link/disassembly campaign or old model replay is authorized by this contract. Toolchain linking of the Rust compiler/test executables is part of the build, separate from emitted audio programs. Source/build/test admission and fresh usage/resource checks remain required before commands run.

## Source epoch and resources

The predecessor is completed C096 checkpoint `7d72d9b3742b676d288e6871d24c1d573481651f`; its four roots are now closed at76 files/6,654,367 bytes. All C095/C094 and older adverse evidence stays retained. H97/BEFORE_SOURCE_01.json binds a successful full before-source check of1,008 source expectations/nine tools and byte-exact snapshots of lib/main/plan/invariants before production edits. Only actually changed historical paths become aliases in the final successor manifest; unused snapshots remain retained evidence.

The new source guard must explicitly join immutable historical aliases and a complete current source map/namespace. Do not mutate old guards/manifests/globals or run their source checks against deliberately changed production paths. Preserve all nine tools, namespace/config coverage and source dependencies, including six Rust examples. Old definitions may be reused for metadata/resources through their normal interfaces without executing old campaigns; current-source admission belongs to the reviewed new epoch.

Plan a2 GiB isolated build tree,64 MiB shared output and64 MiB temporary capacity. Required free C is100,066,236,349 bytes = retained97,784,534,973 +2,147,483,648 +67,108,864 +67,108,864. Retain D4 GiB, RAM8 GiB, available commit4 GiB, old holds/caps/contingency and Git-growth policy. The before-source preparation observed sufficient actual resources. No compiler/test command has run in C097. Final build/command identities, deadlines, target inventory and test plan still require independent review; ordinary usage/reset/time must be fresh and there is no percentage floor.
