# C104 default internal LLVM source emission

Status: C104_SOURCE_PROPOSAL_NOT_EXECUTED

The proposed slice emits the maintained default internal LLVM module for the unchanged C102 MathVoice source. It follows C103's actual Program/Plan inspection without treating its observed value/context sizes as independent goldens or machine-stack bounds. It changes no production source, frontend, dependency, numerical policy, host, ABI or optimization. This proposal author has not imported a project module or run the harness, compiler, emitter, descriptor/query generator, linker, reference evaluator, model, host, DSP or benchmark.

## Source and reused calls

The standalone source is [internal_llvm_emission_01.rs](internal_llvm_emission_01.rs). It embeds [math_voice.aud](../../../examples/math_voice.aud) with `include_str!`, requests explicit entry `MathVoice`, calls `musicalqlang::compile` once and `Plan::lower` once on that returned Program. The source remains SHA256 `a1a77b9665672885d09b80c7988eeab53909bb58e4e8845809c7443b9d74d448`,692bytes. The future compiler library is the admitted C101 rlib `a3596a945cbbb6b4e793b896ad1eab9dc665fc6a84a27993a34184164baf3c98`, and the frontend rlib is `ce560e4885e66b84512739c0b0bb5a588cb931ee37b26c7b0e108b437003353d`. A later input/freeze must rejoin their actual paths, clean original build evidence and physical bytes before use. There is no Cargo, library or frontend rebuild in this proposal.

After lowering, the harness calls existing `module::descriptor(&plan)`, `llvm::emit(&plan)`, `module::llvm_query(&descriptor)` and `plan.dump()` exactly once each. `llvm::emit` uses the current Legacy literal/default float route and Legacy interval divisions. The resulting module is exactly `kernel + &query` in one compilation unit, the same construction as the default LLVM branch of [artifact.rs](../../../src/artifact.rs). It is not two translation units and does not change optimizer visibility, linkage or default options. `Options::default()` is read for the JSON description; this is not another emission. Existing Plan, descriptor identity/query serialization and Plan dump APIs provide the payloads. The small JSON reporting/escaping pattern follows the held C103 standalone inspector, without a new dependency or artifact loader.

The intended ABI exports from the current emitter/query source are `mq_tick_v1`, `mq_process_v1`, `mq_query_v1`. The JSON labels these as intended names, not observed COFF exports. Legacy/default configuration does not adopt Interned literals, first-frame division reuse, noimplicitfloat or a public completion storage mode. The internal host's4096frame/1024event capacities remain descriptive existing bounds, not an execution request or a new processing-effect admission.

## Fixed outputs and exclusive ownership

The future build root is `P/artifacts/build-C104-01`; Root's later reviewed build command must set `CARGO_MANIFEST_DIR` to the exact repository `P`. The proposed harness executable is `B104/c104_internal_llvm_emission.exe`. Its only accepted argv is that executable, with no arguments, environment-selected path or source operand.

The caller creates `P/artifacts/checkpoint-C104-01` under its own source/resource admission. The harness exclusively creates the initially absent child directory `emission`. If it already exists or its parent is absent, the harness refuses without adopting or overwriting it. All writes use `create_new(true)` and the only child filenames are:

| File | Exact construction |
| --- | --- |
| `llvm.descriptor.bin` | Existing `module::descriptor` bytes |
| `llvm.ll` | Existing default `llvm::emit` string followed by existing query string, with no inserted normalization |
| `llvm.plan` | Existing `plan.dump()` UTF-8 bytes |
| `REPORT_01.json` | The one-line actual emission report, also written to stdout on normal publication |

Each write is capped at2MiB before file creation, flushed, and checked for its actual written extent. The report lists successful payload writes and lengths only; it does not store a circular hash/length of itself. The future outer recorder hashes every physical file and verifies exact namespace. No hashes, artifact certificate or successful object/image admission are fabricated by the Rust report.

The harness retains partial payload files on error and never rewrites a failed report. If report publication itself fails, stdout changes to a failure record with stage `report-write`; any partial/existing report bytes remain untouched. If it never acquired the output directory, it emits failure JSON to stdout without writing inside an unowned directory. Wrong arguments refuse before directory creation or any compile/lower/emission call. A future producer must preserve the failed attempt and use an explicitly reviewed additive recovery rather than retrying this same output root unchanged.

## Actual report and independent acceptance

The JSON schema is `musicalqcompiler.internal-llvm-emission`, version1. Successful reporting status is `C104_INTERNAL_LLVM_EMISSION_REPORTED`, not PASS or artifact admission. Failure status is `C104_INTERNAL_LLVM_EMISSION_FAILED`. The report records actual source bytes/entry/language revision, output-directory ownership, successful file lengths, kernel/query/combined lengths, default-route fields and intended exports. Program and Plan observations include their actual counts/output IDs/completion/resource presence, Plan raw initial vectors/types/context words and FP mode. Separate join booleans describe actual name/input/value-count, raw initializer/type, write/output and no-completion/table/delay agreement. They are observations for Root's independent comparator, not a replacement for C103's slot/group inspection or a numerical oracle.

Explicit successful harness counters are one each for frontend compile, Plan lower, module descriptor, LLVM emission, query construction and Plan dump. They count those harness entrypoints, not every internal verifier invoked by them. Artifact-build calls, external tool commands, reference ticks, host calls, generated-DSP executions and benchmark calls are all zero. Object/image produced and artifact/runtime admitted flags are false. Default options and Plan/context metadata describe this source stage only; physical CPU, stack, external alias safety, execution and timing claims are absent.

Root independently reviews the harness and freezes exact source/include/lib/tool/command/configuration identities before any build or run. Later actual admission must parse and bound the raw JSON, rederive file extents/namespace, confirm the counters/joins and false authority, independently inspect the LLVM definitions/default operations, and verify the embedded query descriptor against the retained binary descriptor and actual Plan identity. Every raw failure/capture and source/resource/usage/cleanup postcheck must be retained. This source-only package author does not self-certify that later outcome.

## Later bounded tools and runtime boundary

The harness deliberately does not call `artifact::build` or its nested `Command::output` helper. Future explicit held-tool jobs should mirror the current default artifact implementation: LLVM22.1.8, `--target=x86_64-pc-windows-msvc`, `-march=x86-64`, `-ffp-contract=off`, `-O3`, IR input and the deterministic object token `-mno-incremental-linker-compatible`; optional optimized-IR retention is a separately enumerated command. LLD retains `/dll /noentry /nodefaultlib /machine:x64`, the three exact exports, `/timestamp:0 /nxcompat /dynamicbase`. Root must freeze actual absolute argv/tool hashes rather than execute these prose fragments. Tools run through the existing qualified bounded Job/capture composition, not through inner unbounded pipe captures. There is no tool installation or probe in this harness.

Fresh object/listing/image review remains necessary before loading the resulting DLL. Existing COFF/PE logic can be narrowly adapted for the three internal names; public eight/ten-export completion certificates are not transferable authority. No new virtual machine, host, event protocol or broad historical campaign is proposed. A separately gated future correctness child can reuse the prepared internal `Instance::process_events` interface, source-derived/reference checks and the C102 schedules. C104 source emission itself applies no automation, generates no audio and measures no performance. C102's648 planned future callbacks, C103's observed313values/331context words and current18finite runtime profiles remain separately attributed facts, not newly completed work here.
