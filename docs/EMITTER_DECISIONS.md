# Emitter decisions

The opt-in decision report explains the compiler's existing C022 first-frame division policy. It covers every F32 division in the verified scalar Plan, including divisions that this policy cannot reuse. Without the new flag, existing command output and help remain unchanged.

## CLI

Inspect structural eligibility without generating LLVM text:

```powershell
audioc inspect SOURCE.aud --decision-report inspection --llvm-interval-divisions first-frame
```

Generate the real internal LLVM module in memory and report its decisions:

```powershell
audioc inspect SOURCE.aud --decision-report emitted --llvm-interval-divisions first-frame
```

Both commands print JSON. Emitted mode returns the report, not the LLVM text. Neither command writes an artifact, invokes an external object compiler/linker, loads generated code or processes DSP. The flag requires `inspect`; existing option restrictions still apply.

The policy matches only a division whose numerator is a direct Plan parameter read and whose denominator is a direct sample-rate node. Derived expressions, reversed operands and other denominators do not qualify. Each source occurrence is considered separately. Reuse is limited to one nonempty internal LLVM block invocation, after that occurrence's original first-frame computation. Parameter reads remain volatile per frame; no cache survives the invocation. Tick, public and Native routes gain no reuse from this policy.

## Reading the report

| Disposition | Meaning |
| --- | --- |
| `eligible` | The direct shape and requested route qualify, but this is inspection; no capture/reuse was emitted. |
| `disabled` | The shape qualifies, but the selected policy is the default `legacy`. |
| `applied` | The real internal block emitter generated that occurrence's first-frame capture/reuse and recorded its value ID. |
| `refused` | The shape, route or resources fall outside this policy's supported scope; the reason identifies why. |

For example, omitting `--llvm-interval-divisions first-frame` retains `legacy`, so direct matches in a supported inspection are disabled. A refused shape does not by itself reject the whole program: that division retains its ordinary computation while other eligible occurrences may receive reuse.

`row_scope` is `all-f32-divisions`. Rows include Plan value and operand IDs, operations, types, raw byte spans, numbered parameter slots, eligibility and decision reasons. `counts.direct_matches` counts the exact structural shape independently of the disposition counts. Multiple lowered occurrences can share a source span; use their value IDs to distinguish them.

To inspect an unsupported route explicitly:

```powershell
audioc inspect SOURCE.aud --decision-report inspection --llvm-interval-divisions first-frame --backend native
```

This produces refusal data and does not invoke the Native emitter. Requesting `--decision-report emitted` with Native, public ABI or tick kernel fails explicitly, without fallback. Table/completion restrictions of the actual internal emitter also remain in force. Inspection can describe those restrictions without admitting emission.

Applied describes generated capture/reuse in source LLVM text. It does not establish retention in optimized machine code, native execution, correctness qualification or a speed improvement. The report grants no runtime permission.

## Library API and provenance

`decisions::inspect_interval_divisions(&plan, policy, route)` returns a typed `Report` that never earns Applied. `llvm::emit_with_interval_divisions_report(&plan, options, policy)` returns an `Emission` after real in-memory internal LLVM emission. Use `Emission::ir()`, `Emission::report()` or `Emission::into_parts()` to access the text and report. Existing string-returning emitter APIs remain available.

`Report` exposes `policy()`, `route()`, `route_refusal()`, `emitted()`, `decisions()`, `direct_values()` and `applied_values()`. `Report::json(Some(path))` serializes the report using the existing JSON escaping helper; `None` serializes a null path with absent provenance. The numerical-policy identity comes from `numerics::policy()`.

The optional path is a caller-supplied label, not a source-content binding. The CLI uses the operating system path's lossy display form. Nondefault spans are raw Plan byte ranges; they are not range-checked or checked for UTF-8 boundaries against that label. The default 0..0 span is marked `default-or-missing`. JSON explicitly reports source-content binding and source-span validation as unverified. No line/column mapping or parameter-name reconstruction is implied.

## Validation evidence

The finite validation contract covers applied/refused decisions, provenance, complete emitted-byte compatibility and real CLI controls. Its source reviews and, when available, bounded build/test results are recorded under [C108](development/C108/RESULTS_01.md). Consult that evidence for completed and unverified checks; the interface itself grants no generated DSP or performance qualification.
