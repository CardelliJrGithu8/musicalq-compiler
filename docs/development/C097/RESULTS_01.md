# C097 structured compiler diagnostics

Status: C097_STRUCTURED_DIAGNOSTICS_PASS

The compiler now exposes source-aware diagnostics through additive `compile_diagnostic` and `Plan::lower_diagnostic` APIs. `audioc check SOURCE.aud --diagnostics json` uses that same semantic path and a versioned JSON envelope. Existing compile/lower string APIs and default human output remain compatible. [Diagnostic formats and API](../../DIAGNOSTICS.md) describe the interface.

Frontend errors retain their actual message/span with MQC-F0001 and the truthful combined frontend phase. The existing unsupported-delay refusal has MQC-L0001, an actual use/write/declaration location and a related declaration where available. Other untyped lowering failures use MQC-L0000 with null location. Checked lowering preserves earlier validation and error precedence. The pinned frontend, syntax, dependencies, numerical policy, emitters and runtime interfaces remain unchanged.

## Actual validation

| Scope | Result |
|---|---|
| Fresh offline locked all-target compilation | PASS: 41 actual signatures, exactly the retained 40 plus c097_diagnostics; all six Rust examples compiled |
| Build artifacts | PASS: all 82 reported paths / 903,808,540 bytes independently rehashed; selected test and normal CLI identities bound |
| Selected Rust harness | PASS: five methods, zero failed/ignored/filtered; six actual JSON markers independently parsed |
| Real CLI | PASS: 14 invocations: three retained B83 checks, nine current source checks and two current argument refusals |
| Human compatibility | PASS: exact retained/default/explicit-human stdout/stderr for valid, frontend-error and delay-error sources |
| JSON data | PASS: stream/exit routing, schema/codes/phases/paths, actual byte spans/related declaration and literal escaping |
| Command controls | PASS: exit1 accepted against expected1; exit2 refused against expected1 with clean raw process evidence |
| Source/history | PASS: 1,034 physical expectations, three aliases, 14/16/29/61 namespaces, nine tools, 23 configuration predicates and complete C096 seal |
| Usage/resources/cleanup | PASS for both phases and all 18 commands, with no percentage floor |

The actual frontend range is 51..58 for missing. Delay selects 90..93 for tap, with related 44..51 for history. The source-bound passed Rust methods also assert LF/CRLF/tabs and non-ASCII byte offsets, valid explicit entry selection, syntax/entry failures, write-only delay fallback, earlier malformed-Program/table/frontend precedence and unavailable locations. Synthetic serializer probes remain distinct from real compiler diagnostics.

All 22 actual warning identities/multiplicities match C083; no new/removed warning identity or compiler error appears. Every test harness and Rust example compiles; only c097_diagnostics executes. Runtime coverage remains 18 selected finite profiles and zero complete Legacy18 cells. Historical test/model campaigns, generated DSP, host/render, emitted-object/link/disassembly and performance experiments are outside this validation.

## Recorded execution

Build session 87521 terminates 0 at a69507; test session 40825 terminates 0 at 4cbdf3. Cargo's observed 56.50457440000173 seconds is containment data, not a compile-speed comparison. Its Job records 90 lifetime processes and 464,453,632 peak committed bytes. A residual descendant at primary exit is explicitly terminated and cleanup verifies the tree. All 18 bounded commands retain invocation/result/stdout/stderr before acceptance, with no deadline, capture, close or cleanup error. The deliberate exit2 refusal is a passing causal control.

Recorded commands, for provenance rather than unchanged replay:

```powershell
& 'C:\Python313\python.exe' -I -E -B scripts/c097_validate.py --phase build --source-review-sha256 e1982e133ead80f68ffecc772f79527ded02929b07075884cbbcdf8d8f246e04 --usage-context 'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\development-C097\USAGE_BUILD_02.json'
& 'C:\Python313\python.exe' -I -E -B scripts/c097_validate.py --phase test --source-review-sha256 e1982e133ead80f68ffecc772f79527ded02929b07075884cbbcdf8d8f246e04 --usage-context 'C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\development-C097\USAGE_TEST_01.json'
```

Build receipt SHA `3a77c50b96a5cc832e4bc9bb9d6a1df5b3a49c0bbf2533327134d5751ae9336f`; build postcheck `c4a8ec86136f19160c62241741fb48a45339f94dd992ec87c8df1f8e236f01f1`. Test receipt `d76c7f853ceb740575b7b28b50774d3d81b9a73bfc0dcb2b0faa93f3055ffee8`; test postcheck `06787f7a7efa1f5762eacd26f562c4418e3bfae4045b13c956b4a99274a11267`. Final usage ages are 74 seconds for build and 58 for test, with actual ordinary permission and the retained reset. Full independent source/resource/usage postchecks have null action errors and empty error arrays.

[Source admission](SOURCE_REVIEW_01.md) composes five attributed component reviews. Machine's [build-data review](BUILD_DATA_REVIEW_01.md) verifies raw Cargo signatures and every reported artifact, with core authorship disclosed. Native's [process review](ACTUAL_PROCESS_REVIEW_01.md) verifies all 18 command sets / 72 raw evidence files, with CLI/test authorship disclosed. Root's [literal diagnostic review](ACTUAL_DIAGNOSTIC_REVIEW_01.md) independently checks raw JSON and legacy comparisons; root did not author the Rust implementation or producing runner.

All 1,008 historical logical expectations, exact before-source originals and prior failed campaigns remain preserved. The initial unused build-usage observation launched nothing; build obtained a separately fresh second observation. There was one build and one test phase, with no producing retry. Source freeze `db2894f659cf1edf558dc1ed64dad237cc9387a49cf0359cc538def64c697c7a` and its immutable inputs remain unchanged.

## Next unfinished scope

Processing-effect admission is next: select an actual supported entry, follow emitted helper edges, bind resource/trust assumptions and distinguish permitted/violation/unknown with meaningful controls. The closed Plan enum alone cannot establish this. Broader typed causes, other-command JSON and source-level applied/refused optimization reports remain open. This finite slice does not close their combined milestone or establish realtime safety.
