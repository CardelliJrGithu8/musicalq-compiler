# Compiler diagnostics

`audioc check`, `inspect`, `analyze`, `build` and `render` accept `--diagnostics human|json`. Human output is the default. JSON output gives tools the compiler's source locations and stable diagnostic identifiers. [C097 check evidence](development/C097) · [C287 inspection and analysis](development/C287) · [C290 internal builds](development/C290) · [C291 public builds](development/C291) · [C292 offline renders](development/C292) · [C293 specialized reports](development/C293)

```text
audioc check example.aud
audioc check example.aud --diagnostics json
audioc inspect example.aud --diagnostics json
audioc analyze example.aud --analysis dependencies --diagnostics json
audioc build example.aud --abi internal --diagnostics json --out build-output
audioc build example.aud --abi public --diagnostics json --out public-output
audioc render example.aud --diagnostics json --out render-output
```

A successful JSON check exits 0 and writes one envelope to stdout:

```json
{"schema":"musicalqcompiler.diagnostics","version":1,"ok":true,"diagnostics":[]}
```

A frontend or lowering failure exits 1 and writes one envelope to stderr, with `ok:false` and one diagnostic. Its fields are `code`, `severity`, `phase`, `source_path`, `message`, `primary` and `related`. `primary` is either `null` or `{ "start": N, "end": N }`. Each related location has a `message` and a `span` with the same coordinates.

Locations are half-open UTF-8 byte offsets into the original file named by `source_path`. For a rooted lowering error, the compiler maps the location back through the source graph, including any original BOM and CRLF bytes. An imported processor can therefore name its own file. Related locations refer to that same file, and an unavailable primary location stays null. JSON strings retain Unicode and escape control characters, quotes and backslashes.

| Code | Phase | Meaning |
|---|---|---|
| `MQC-F0001` | `frontend` | The pinned frontend's source error. Its current API combines syntax and semantic failures. |
| `MQC-F0002` | `frontend` | Source-module resolution or compilation failed. The message carries the rendered module diagnostic. An available location identifies the entry or imported file and its raw span. Graph and provider failures without a frontend location retain the entry label and a null primary. |
| `MQC-F0003` | `frontend` | The entry file contains invalid UTF-8. The primary selects the first invalid sequence or the incomplete sequence at the end of the file. |
| `MQC-L0001` | `lowering` | Unsupported delay lowering. The primary location selects an actual use, write or declaration; related data identifies its declaration when available. |
| `MQC-L0000` | `lowering` | Other lowering failures without a typed source cause. The primary location is null. |
| `MQC-B0000` | `public-admission` | Another public build profile or layout refusal. |
| `MQC-B0001` | `public-admission` | A mono public ring delay needs SSA storage. An available fixed-delay use and declaration identify the cause. |
| `MQC-B0002` | `public-admission` | The public multichannel module needs SSA storage. |
| `MQC-B0003` | `public-admission` | The selected backend cannot emit a public ring delay. |
| `MQC-B0004` | `public-admission` | The selected backend cannot emit this public multichannel module. |
| `MQC-B0005` | `public-admission` | The automatic public table route needs LLVM with SSA storage. |
| `MQC-O0001` | `optimization` | Static choice inspection cannot fold the selected Plan under the ordinary mono CLI contract. The primary location is null. |

Successful `inspect`, `analyze`, `build` and `render` calls write their usual stdout. Internal build, render, dependency analysis and interval-division inspection cover source compilation and Plan lowering. Processing analysis reports source compilation, Plan lowering and processing setup failures in the diagnostic envelope. Its accepted and denied inspection reports use the processing schema. Public build uses the same lowering and source admission checks as the selected artifact factory. With JSON diagnostics, it reports those failures before starting output or cache work. Toolchain and later emission failures use the standard CLI error and existing build-state receipts. Callback-scoped floating-point inspection covers source compilation to the typed Program, then uses its dedicated report schema. Arguments, file I/O, WAV validation and render execution failures use the standard CLI error output.

Library clients can call `compile_diagnostic(source, entry, source_path)` or `Plan::lower_diagnostic(program, source_path)`. Both return the same checked Plan on success. The diagnostic exposes `json()`; `diagnostics::check_json` wraps an optional diagnostic in the check envelope. The caller supplies the library source path. Existing `compile` and `Plan::lower` continue to return their legacy string errors.

## Raw locations for interval-division reports

Add the raw location option to either the inspection or emitted interval-division report.

    audioc inspect main.aud --source-root . --decision-report inspection --decision-locations raw

The option selects version 2 of the emitter-decisions schema. Each division and operand has a location with a module ID, SHA-256 of that file's raw bytes, and half-open byte offsets. For a standalone file, the module ID is null and the entry path identifies the file. An unavailable source location is null. Rooted reports include the raw graph identity from the same frontend load used to build the Plan. Compare the reported file digest before applying offsets to a working copy. The original span field still carries the Plan coordinate and retains its existing validation flags.

Omitting the option selects version 1. The emitted variant still describes in-memory LLVM text emission. Qualification of object code and DSP execution is separate.

## Callback-scoped floating-point inspection

```text
audioc inspect example.aud --decision-report callback-fp
```

This report selects the fixed Windows x64 public LLVM O3 SSA stereo event experiment. Use `--processor` or `--source-root` for the same source resolution as a build. Explicit build route flags are rejected so the request always has one interpretation. The CLI writes one versioned JSON object. `decision: applied` records that the compiler emitted the exact candidate LLVM IR in memory. The `emission` object includes its SHA-256, the public state size, and the declared event frame size. `decision: refused` gives a stable reason code and the corresponding compiler message. Use `--diagnostics json` for typed source compilation errors. Argument and file errors use the standard CLI error path.

Library callers can pass a compiled Program to `public::inspect_callback_fp`. Inspection and the explicit build share Plan lowering, wrapper admission, layout, event frame checks, and candidate IR emission. Machine code, linked-image admission and performance have separate evidence.
