# C026: two relocated compiler CLI builds

Status: **SOURCE-ONLY PROTOCOL DRAFT; NOT ACCEPTED FOR EXECUTION.** Written 2026-10-08. Root must finish and checkpoint C025, record that exact checkpoint as `base_commit`, and obtain independent acceptance of the concrete recorder, validator, controls, declaration, literal fixture and retained-data reader before any C026 producing command. This document does not grant that acceptance.

The question is whether the current compiler library and CLI, with the exact twenty-file frontend admitted by C025, can build from two fresh local source locations with empty, separate Cargo homes and target directories and reproduce selected semantic, machine and waveform artifacts. This is an M0 source/dependency relocation gate with the installed Windows tools. It is neither fresh-machine tool provisioning nor a performance experiment.

## Boundaries and source admission

Preserve the original compiler `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, all compiler/backend source, frontend pin `63963bbcaf10b6cf01e1df1909239981d4a192a1`, IR/ABI/defaults, `MAX_VALUES=16384`, KEEL and sibling language/integration work. Do not use the live frontend repository, promote a new pin, install tools or rerun C025 extraction. There is no generated C/C++/Rust audio intermediary. Rust builds the existing compiler; original Native or LLVM produces and executes each audio module.

The compiler library/CLI source closure consists of the original manifest, lock and toolchain file plus exactly these nineteen `src` files: `artifact.rs`, `compact.rs`, `host.rs`, `invariants.rs`, `lib.rs`, `llvm.rs`, `main.rs`, `module.rs`, `native.rs`, `native_alloc.rs`, `native_public.rs`, `output.rs`, `plan.rs`, `public.rs`, `public_events.rs`, `public_image.rs`, `public_object.rs`, `reference.rs` and `voice.rs`. Preserve their physical bytes, including line endings. No complete test/examples/history tree is required for `--bin audioc`; this experiment does not reproduce the 131-test suite.

Admit C025 only after its final validation, independent receipt, source publication/outcome and durable hashes pass. Bind its exact source-receipt identity, raw Git membership proof, original twenty file paths/modes/blob IDs/SHA-256/lengths and accepted destination. Revalidate every admitted source byte before copying and before each build. Each relocated tree receives an independent ordinary-file copy from that accepted snapshot; tree B must not copy tree A. Do not add a modified receipt inside the frontend source population. Store each copy receipt beside its source tree, linking the C025 receipt and complete destination hashes. The original frontend manifest/build script/config/toolchain bytes remain intact in both copies.

The matrix inputs are exact bytes of `examples/gain.aud`, `examples/recurrence.aud`, `examples/integer_pulse.aud`, `examples/math_voice.aud`, `docs/development/C013/poly.aud`, and the new literal fixture declared below. Freeze them before execution. Copy each input independently into each tree's inputs directory; CLI request records bind the copied input and original source identity.

## Fresh locations and manifest difference

Use C024's unchanged `Entry.claim` before review/HEAD/tool queries, allocation, copies or child processes. An existing final receipt, reservation or outcome closes the producing entry. Allocate only one new numbered attempt after the claim. All producing paths must be canonical, ordinary attempt-owned paths; aliases, traversal, junction/reparse ancestors or occupied destinations refuse.

The fixed layout is `attempt-NN/tree-a/compiler`, `attempt-NN/tree-a/frontend`, `attempt-NN/tree-a/cargo-home`, `attempt-NN/tree-a/target`, and correspondingly `attempt-NN/tree b with spaces/...` for B. Both Cargo homes and target directories are absent before creation and empty before the first Cargo command. Share neither Cargo cache nor target outputs. Do not seed either from `.tools/cargo`, `target`, the other tree or accepted binaries.

Generate a new compiler manifest in each compiler directory by replacing the one `musicalqlang` Git dependency with `musicalqlang = { path = "../frontend" }`. Preserve all package/bin/release-profile settings. Explicitly isolate the generated package using a fixed `[workspace]` stanza with `members = ["."]` and `resolver = "2"`; declare this extra stanza before execution. It prevents accidental parent workspace membership. The final generator must prove parsed equivalence of all remaining original manifest settings and verify this exact dependency/workspace difference. No patches, source replacements, extra dependencies or per-tree codegen differences are allowed. Do not copy the old Git lock into the generated manifest as if it were a path lock.

## Tool and configuration gate

Resolve actual installed Cargo and Rust compiler binaries for Rust **1.90.0**, not rustup proxies. Pin absolute executable paths, before/after SHA-256 and retained `cargo --version --verbose` / `rustc -vV` output; require the Windows `x86_64-pc-windows-msvc` host. The LLVM version reported by Rust is its own toolchain component; do not conflate it with the separately required audio LLVM **22.1.8**. Bind the four actual audio executables `clang.exe`, `lld-link.exe`, `llvm-objdump.exe`, `llvm-readobj.exe`, their hashes and version outputs, with an explicit identical `MUSICALQ_LLVM_BIN` for both CLI processes. Preserve the C022 LLVM identity or stop on a tool change.

Inspect and retain the presence/absence and bytes of both `.cargo/config` and `.cargo/config.toml` at each Cargo working directory and every ancestor, plus each fresh Cargo home. Reject undeclared effective configuration, includes, source replacements, profile overrides, wrappers and runners. Cargo searches from the process working directory and its parents. The copied frontend's own `.cargo/config.toml` is retained for its build script's read; it is not promoted to root Rust flags. [Cargo configuration](https://doc.rust-lang.org/cargo/reference/config.html).

Construct and record the same controlled child environment for A and B, differing only in attempt-owned paths: absolute `RUSTC`, separate `CARGO_HOME`/`CARGO_TARGET_DIR`, explicit Windows target linker, `MUSICALQ_LLVM_BIN`, and the declared installed MSVC/SDK environment and PATH. Reject inherited `RUSTC_WRAPPER`, `RUSTC_WORKSPACE_WRAPPER`, arbitrary `RUSTFLAGS`, encoded/build/target rustflags, Cargo profile/source overrides, runner or extra config values; do not silently reinterpret or strip an unexpected codegen input and claim ordinary equivalence. Capture relevant effective variables without unrelated credentials. Neither tree invokes `scripts/env.ps1`, rustup, downloads or an inherited Cargo cache.

The Rust MSVC linker and SDK are separate from the audio DLL's no-runtime-import LLD link. Resolve an absolute installed linker and bind its executable and relevant SDK/tool directory identities/version, library search paths and verbose link/build records. Bind Rust sysroot path/version and installed host library identities used by both builds. Installed DLLs/system libraries remain declared shared external prerequisites, not newly provisioned dependencies. If those inputs cannot be characterized, stop with the missing prerequisite instead of changing a machine setting.

## Producing sequence and bounds

Root owns all producing and native commands. First archive exact source bytes, protocol/declaration, implementation/control sources, literal oracle, independent acceptance, C025 closure, historical C023/C024/C025 identities and incoming handoff. Record tool/environment/configuration admission and absence/empty-directory evidence before build work. Every command uses an argument array, explicit working directory and controlled environment, retaining stdout, stderr, arguments, return code and elapsed wall time. Preserve output on timeout; do not merge stdout/stderr without preserving the streams individually.

Before either fresh Cargo build, copy the unchanged previously qualified C022 CLI to an absent `attempt-NN/reference/compiler/audioc.exe`, admitted by SHA-256 `7a6651e52500be1359294bdc06a712cb55253e1a716a1f22e94281459d1842c4` and the successful C022 executable/source closure. Do not rebuild the original compiler. Independent copies of the six frozen fixtures feed this reference CLI's complete seventeen-cell matrix into separate absent reference output directories. Retain and validate these newly produced reference modules/WAVs as C026 data; they are not old C022 audio observations. Stop on reference failure before spending build work. The reference process has the same admitted audio tools and options as A/B.

For A, then B, use the admitted actual Cargo executable in that tree's compiler directory:

1. `generate-lockfile --offline --manifest-path Cargo.toml` (120-second bound).
2. `metadata --offline --locked --format-version 1 --manifest-path Cargo.toml` (120-second bound).
3. `build --release --offline --locked --bin audioc --target x86_64-pc-windows-msvc -vv` (600-second bound).

The generated lock must contain exactly compiler and frontend packages, with no Git/registry source or checksums pretending to establish frontend content identity. Metadata must show exactly those two resolved packages, the sole local dependency edge and manifests/source target paths confined to the respective tree. Inspect the locked file again after build. [Lock generation](https://doc.rust-lang.org/cargo/commands/cargo-generate-lockfile.html), [metadata](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html).

Retain all frontend build-script outputs and actual Rust compile commands; verify the emitted compiler path is that tree's `target/x86_64-pc-windows-msvc/release/audioc.exe`. Record its complete hash, but do not require A/B executable byte equality: embedded build/diagnostic paths and package identity can differ. Freeze each built executable before CLI requests and recheck it after every request. Invoke the executable directly; do not use `cargo run`, a copied prior CLI or a fallback backend.

Run `check` and `inspect` once for each of the six fixtures in each of reference, A and B, with explicit processor selection. Retain stdout and verify `inspect` is the exact Plan dump later emitted by every artifact for that source. These are twelve read-only requests per CLI, thirty-six total. Native/LLVM producing requests follow in the declaration's fixed row order, each with a 120-second bound, fresh absent output directory and expected exit zero. The reference matrix precedes fresh builds; complete A's build/matrix before starting B.

## CLI matrix and independent waveform witnesses

Every positive request is `render INPUT --out ABSENT_DIR --processor NAME --abi internal --backend BACKEND --llvm-opt OPT --kernel block --seconds 0.01`, with `--llvm-literals legacy --llvm-interval-divisions legacy` except Poly's explicit Interned literals. Default-off first-frame, public, native-allocated, tick restrictions and pointer recomputation are outside this slice.

| Fixture / processor | Required variants per CLI | Frames per variant | Meaning |
| --- | --- | ---: | --- |
| `gain.aud` / `Gain` | Native O3, LLVM O0, LLVM O3 | 480 | Input/parameter lowering and relocation; CLI supplies zero input |
| `recurrence.aud` / `Memory` | Native O3, LLVM O0, LLVM O3 | 480 | Stateful/function source closure and relocation; CLI supplies zero input |
| `integer_pulse.aud` / `IntegerPulse` | Native O3, LLVM O0, LLVM O3 | 480 | Typed state and independent square-wave words |
| `math_voice.aud` / `MathVoice` | Native O3, LLVM O0, LLVM O3 | 480 | Embedded math/voice frontend source and actual nonzero rendered output |
| literal fixture / `RelocatedSteps` | Native O3, LLVM O0, LLVM O3 | 480 | Fresh independent literal stepped waveform |
| original `poly.aud` / `Poly` | Interned LLVM O0, Interned LLVM O3 | 480 | Exact eight-voice Plan/machine relocation; default notes are inactive |

This is exactly **17 successful builds/loads/renders per CLI: 17 original reference and 34 relocated, 51 total**, and **24,480 total rendered frames** if complete. CLI parses seconds as f32; acceptance reads each actual WAV length and requires exactly 480 frames, rather than inferring it from the text flag. Gain, Recurrence and default Poly silence does not qualify nonzero effect input, active Poly audio, events or lifecycle. MathVoice must have finite nonzero output. Poly must retain the exact 2,049 values, 64 states and 37 parameters and the original source bytes. Poly Native or Legacy-literal LLVM builds are not required or silently substituted; the accepted C022 Interned internal paths are the selected matrix.

Freeze `docs/development/C026/literal-steps.aud` with exactly this source before execution:

```text
processor RelocatedSteps {
    state index: i32 = 0;
    output y: f32;
    process {
        y = select(index == 0, -0.5,
            select(index == 1, -0.375,
            select(index == 2, -0.25,
            select(index == 3, -0.125,
            select(index == 4, 0.125,
            select(index == 5, 0.25,
            select(index == 6, 0.375, 0.5)))))));
        index <- select(index == 7, 0, index + 1);
    }
}
```

The independent reader uses only integer/byte operations and the literal repeated word table `[bf000000,bec00000,be800000,be000000,3e000000,3e800000,3ec00000,3f000000]`, sixty repetitions, for all nine literal renders. It must not import the producer, compiler, Plan evaluator or execute floating arithmetic. Default IntegerPulse has exact `3e800000` for frames where `floor(frame/32)` is even and `be800000` otherwise, for all nine pulse renders. The oracle follows the pre-commit `positive` state; the first negative frame is 32. These independent words are declared before source compilation.

Parse the original 44-byte float-WAV header, RIFF/data sizes, IEEE-float format 3, mono, 48,000 Hz, four-byte alignment, 32-bit samples and the complete 1,920-byte data population; require no trailing data. Preserve complete unquantized output. The literal source and expected table are separate frozen inputs; source syntax/type failure rejects this attempt and retains its output before any separately reviewed correction.

After its positives, each CLI receives two expected preflight refusals with absent source/output paths: Native plus Interned literals, and Native plus FirstFrame divisions. Require exit 1, the exact existing diagnostic, no stdout, no attempted source read and no created output directory. These six total negative requests verify explicit policy admission, not the whole unsupported-feature surface. Finish reference refusal controls before A's Cargo build.

## Equality, actual admission and retained closure

Predeclare raw equality without rewriting output. Across reference/A/B for every corresponding positive row require the complete `.plan`, `.descriptor.bin`, `.source.aud`, `.obj`, `.dll` and `.wav`; additionally Native `.bin`/`.s` and LLVM emitted `.ll`. Record all three pairwise comparisons per corresponding row. Plan spans are part of its dump, so only identical source bytes are compared. Exact WAV equality across the variants is also required for each fixture; Native/LLVM machine files need equality only to the corresponding same-backend/optimization row in the other CLI set, not to one another.

Bind explicit historical C022 baseline paths/hashes in the final declaration before reference execution. The fresh seventeen-cell reference, generated with the exact accepted original CLI and frozen inputs/options, provides a complete practical baseline for relocation. Retained C022 same-source descriptors and machine files additionally anchor existing artifact determinism: the concrete declaration must enumerate audited Recurrence at 48 kHz, IntegerPulse, MathVoice and Poly Interned Legacy-division O0/O3 bindings. Gain's retained `conformance/declared-gain-*` descriptor/machine artifacts may be bound only after its original source/Plan is inspected and the exact declared identity is established; matching prose names do not establish identical source spans. The fresh literal has no prior machine baseline. A missing, mismatched or unaudited historical binding must be resolved before execution, not selected after new results. Cross-tree/original-reference/historical equality plus independent literal/pulse words answer different risks.

All metadata is retained and parsed for fixed language pin, ABI/capacities, numerical policy, target/features, backend/optimization, source/Plan shape and `fallback=false`. It is excluded from the generic machine equality file set. Path-bearing `.optimized.ll`, command/build-state receipts, headers/disassembly, import libraries and Cargo output are provenance: hash and retain complete originals, validate their prescribed facts, and do not normalize them into a claimed raw equality. Source inspection and retained Gain COFF bytes support whole `.obj` comparison with a basename-only file record; a newly encountered path-sensitive whole-object mismatch remains a rejected declared equality, not permission to strip that record after the fact.

Actual CLI render must successfully pass the unchanged generated-call/import admission, LLD/PE export construction, module-query exact descriptor match, Windows x64 load and host processing. Retain actual object/DLL headers/disassembly/commands and successful build-state receipts for every row. Independently inspect PE/COFF and descriptor bytes: target, zero timestamp where declared, owned exports, absence of runtime imports and descriptor content. The source already enforces the internal path's original call checks; this slice must not invent a new stack bound or relax an existing one. C022's separately audited stack/helper evidence remains its own authority.

At completion rehash tools, both manifests/locks, all original/copy sources, fixtures, historical receipts and incoming handoff. Record the complete attempt population, including Cargo outputs and dependency/build-script evidence, without excluding unfavorable diagnostics. The final independently authored retained-data reader checks confinement, source/proof/copy closure, command outcomes, exact declared comparisons, literal/pulse words and all retained hashes without compiler/native/tool invocation. Validation receipt publication uses the unchanged early-entry/exclusive publication discipline.

## Failure interpretation and remaining gates

Preserve every failed source, partial copy/build/render, command stream, timeout and interpretation. Stop the producing attempt on the first undeclared failure or equality/admission defect. Do not continue B or later cells to cherry-pick success after a required earlier failure. Correct a concrete source/protocol defect only in a separately reviewed, frozen successor namespace; never overwrite failed evidence, tune the matrix or retry for a favorable observation. Synthetic controls must cover manifest/metadata escape, mutated admitted source, occupied/aliased paths, unexpected config/wrapper/tool identity, copy failure and early completed-entry refusal without damaging live snapshots or altering Windows privileges.

A complete pass establishes the declared two-tree Windows CLI relocation population and independent pulse/stepped outputs with the installed shared toolchain. Fresh physical-machine installation, tool/SDK distribution, complete regression reproduction, cross-platform behavior, nonzero effect input, event/lifecycle qualification, active Poly/audio/DAW/KEEL acceptance and performance remain separate open gates. Do not retime C023 or infer cost from build durations. Broader table/import contract development must preserve C025/C026's frozen frontend and compiler source while this reproduction gate is active.
