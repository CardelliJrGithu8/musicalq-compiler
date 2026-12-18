# C023 read-only reader path amendment 01

Date: 2026-10-08. Status: author source-ready, pending root/independent source acceptance. No amended reader has executed.

The original frozen reader rejected a Rust canonical saved-file name because it began with Windows's local-drive extended prefix `\\?\C:\`. Python retained that spelling during `Path.resolve`, so ordinary workspace-relative confinement rejected it. The original source, source archive, complete failure log/status and successful producer remain unchanged.

The amendment imports the exact unchanged original reader, wraps only `Evidence.read`, and normalizes a recognized local-drive extended path before the original resolve/confinement/hash checks. Unsupported device/UNC forms reject. It does not strip arbitrary prefixes, alter bytes, relax workspace/run confinement, change descriptors/references/arithmetic/schedule/ratios/quiet/timing gates or execute a native module. Every amended-source/review/manifest/original/failure identity is seeded into the original immutable receipt. A successful replay is retained-data analysis of the existing producer, not a producing rerun.

Root must inspect complete wrapper source and independently reviewed scope, append the explicit amendment acceptance marker, and create `freeze.json` with source/input hashes. The wrapper requires that exact freeze SHA256 as its only argument; source, validation and acceptance changes reject before parsing execution data.

## Independent source-only assessment

The harness author independently inspected the complete wrapper source with SHA256 `abdaf72c3525484347fd21101fdc3eb8be2bced1f16721c67b2f7626e6817aaf`. No blocker was found for the proposed retained-data replay. This assessment does not grant root acceptance and does not report a reader execution.

The path view removes only the backslash extended prefix followed by an ASCII drive letter, colon and backslash. Relative extended-drive forms and other raw device/UNC prefixes reject; checking the parsed Windows drive also rejects forward-slash namespace spellings. The wrapper then delegates to the unchanged original resolution, workspace confinement and optional worker confinement checks. Its external-tool exception still requires the original expected SHA256. Normalization does not transform JSON, reference, DLL or source bytes: the original reader still hashes the bytes actually read and compares every declared raw FNV/length binding.

The wrapper pins the original frozen reader and validation digests, imports that original source with its main guard inactive, and replaces only `Evidence.read` plus identity seeding in `Evidence.__init__`. It forwards all original read arguments. No descriptor, arithmetic, schedule, classification, timing, quiet-gate or producing-source logic is replaced. The twelve proposed controls comprise one local-drive prefix equivalence, nine rejected namespace forms and two unchanged workspace/worker confinement failures. Root should bind the wrapper, review, original reader, validation and complete first-reader failure log/status into the explicit amendment freeze before authorizing the replay.

## Root source acceptance

C023_READ_ONLY_READER_AMENDMENT_SOURCE_ACCEPTED

Root inspected the complete unchanged wrapper SHA256 abdaf72c3525484347fd21101fdc3eb8be2bced1f16721c67b2f7626e6817aaf and the second source-only assessment before execution. The amendment is accepted only for local-drive Windows path-view normalization before unchanged confinement and byte checks, plus explicit identity seeding and twelve rejection/equivalence controls. No producer/native rerun, numerical expectation, timing gate or schema change is authorized. This review accepts source scope, not an observed retained-data pass.
