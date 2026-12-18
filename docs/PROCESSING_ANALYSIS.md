# Processing analysis

`audioc analyze SOURCE.aud --analysis processing` inspects the compiler's generated LLVM Legacy completion-event path. It follows actual calls from `aud_process_events` through the private processing body and reachable helpers, and reports static effects with emitted-line and call-chain provenance. It generates LLVM text in memory; it runs no object compiler, host or generated DSP.

`--analysis processing-legacy-events` inspects the public mono Legacy LLVM event path for a Program without completion, including fixed delays lowered to ordinary state. It checks the input and output guard sequence and the segment input address. Its report scope is `llvm-legacy-event-source-effects`.

`--analysis processing-mono-table-ring-events` inspects the explicit mono SSA completion effect with immutable tables and delay rings. It checks the exact-size guard, the reachable processing body and immutable table declarations against the selected Plan. Its report scope is `llvm-mono-table-ring-completion-event-source-effects`.

`--analysis processing-generator-table-ring-events` inspects the input-free mono SSA completion route. It checks the output segment offset, the wrapper's transport of the legacy input pointer and the body fields consumed by this route. Its report scope is `llvm-generator-table-ring-completion-event-source-effects`. This selection supplies the LLVM event body directly, so omit build-route options.

```powershell
audioc analyze docs/development/C035/fixtures/computed.aud --analysis processing
audioc analyze docs/development/C035/fixtures/computed.aud --analysis processing --analysis-frames 64 --analysis-events 7
audioc analyze docs/development/C123/fixtures/public_child_delay_01.aud --processor Parent --analysis processing-legacy-events
audioc analyze docs/development/C583/mono-table-ring.aud --analysis processing-mono-table-ring-events --analysis-frames 64 --analysis-events 7
audioc analyze docs/development/C596/generator-table-ring.aud --analysis processing-generator-table-ring-events --analysis-frames 64 --analysis-events 7
```

The default request is 4096 frames and 4096 events, matching the public profile limits. Larger requests, or events with zero frames, are violations. `--analysis-frames` and `--analysis-events` require a processing report selection. Each profile reports unsupported Programs through its existing lowering and emission checks.

The default `analyze` report remains dependency analysis. `--analysis dependencies` selects that same report explicitly. Dependency stability does not authorize processing rescheduling.

## Reading the report

The JSON schema is `musicalqcompiler.processing`, version 1. `permitted` means the selected generated source-effect profile passes its declared assumptions. `violation` identifies a definite forbidden effect or invalid bounded request. `unknown` identifies unsupported, unresolved, malformed or insufficiently bounded behavior. Both violation and unknown block admission; violation dominates an accompanying unknown. Permitted JSON is written to stdout with exit0. Refused reports go to stderr with exit1. The default frontend error is human-readable. With `--diagnostics json`, frontend, Plan lowering and processing setup failures use the compiler diagnostic envelope. Source locations refer to the original file bytes, including imported files. Argument, I/O and setup errors keep the human error route. [Diagnostic schema](DIAGNOSTICS.md)

`call_edges` and `effects` describe static emitted sites, not runtime invocation counts. `ir_line` refers to an LLVM-text line, not a MusicalQLang source offset. `MQC-P0001` identifies violations, `MQC-P0002` unknown effects, and `MQC-P0000` unsupported processing-analysis setup. Diagnostics for emitted causes have null source spans rather than invented locations.

Known allocation, locking/blocking, I/O/logging, unwind and dynamic-compilation callees are violations. Unknown foreign/indirect calls remain unknown. Recognized constrained floating-point operations, exact scoped MXCSR save/work/restore, and the certified fixed private allocations are permitted effects. Unused intrinsic declarations do not count as reached calls. Recursive call graphs and uncontracted helper CFG cycles are unknown.

`resources` separates layout/event bookkeeping, recognized fixed IR allocation extents, and physical stack. Incomplete allocation accounting is a lower bound. Physical stack remains unknown. Region ownership and root/body loop bounds rely on the explicitly reported versioned generator and prepared-buffer contracts; the inspector is a closed emitted-format check, not a general LLVM verifier, alias prover or termination prover. Inspection limits are reported, and exceeding them blocks admission.

The report always leaves machine/image qualification, runtime permission, physical-stack admission, WCET and optimizer decisions unestablished. Those require their separate artifact, host and execution evidence. This source analysis does not establish realtime safety or performance.

## Library API

`processing::analyze_llvm_completion_events(&Program, ProcessingRequest, source_path)` returns either a `ProcessingAnalysis` or the existing structured `Diagnostic` type. The Program-only interface derives the actual Plan, certified Layout, module descriptor and LLVM text through existing compiler APIs. Getters expose those facts immutably, together with status, request, effects and call edges. `module_ir()` retains the exact text analyzed; `json()` is a report, not executable-artifact identity. There is no public arbitrary-LLVM-text admission API.

`processing::analyze_llvm_legacy_events` takes the same arguments and returns the exact IR emitted for the public mono Legacy LLVM event path.

`processing::analyze_llvm_mono_table_ring_events` takes the same arguments and analyzes the exact IR from `emit_llvm_completion_table_ring_effect` with events enabled. The file entry point `processing::analyze_llvm_mono_table_ring_events_file` uses the rooted frontend and structured diagnostics.

`processing::analyze_llvm_generator_table_ring_events` inspects the exact event IR from `emit_llvm_completion_table_ring_generator`. Use `processing::analyze_llvm_generator_table_ring_events_file` for the rooted file and structured diagnostic path.
