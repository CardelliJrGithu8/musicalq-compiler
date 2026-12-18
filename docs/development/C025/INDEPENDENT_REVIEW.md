# C025 independent frontend provisioning review

Date: 2026-10-08. Scope: a pinned twenty-file source snapshot and focused provisioning controls. Two-checkout compiler build and numerical reproduction remain a separate successor. No test, build, compiler, generated module or source extraction has been executed by this reviewer.

## Inspected boundary

The compiler manifest and lock both consume frontend Git revision `63963bbcaf10b6cf01e1df1909239981d4a192a1`. The absolute sibling Git URL and source pin remain unchanged. C024 delivery is the predecessor. Provisioning must read the existing compiler-owned cache rather than the active MusicalQLang integration checkout and must preserve all C023/C024 sources, evidence and outcomes.

## Required provisioning contract

Source admission must bind the exact pinned commit/tree, every allowlisted path's ordinary-file Git mode/blob identity, raw Git blob bytes and SHA-256, and the currently consumed cache file bytes. It must refuse a different revision, missing path, source alias/unexpected file type, byte disagreement, or a changed source during extraction. A matching commit string alone cannot prove that mutable cache files match their Git objects.

The twenty-file closure includes the manifest/lock, build script, package-local Cargo configuration, toolchain metadata, library and target source files, tool helper modules, and embedded `src/math.aud`. The frontend manifest must remain exact and its absence of dependencies must be checked rather than inferred from a copied filename. No manifest, frontend pin, compiler interface, lowering/backend, active language worktree or KEEL edit belongs to this slice.

Destination admission must use a fresh canonical attempt-owned location, reject occupied paths including broken links, and refuse traversal or aliases that escape the declared workspace. All extracted file bytes must be checked against the admitted closure before publishing a new accepted snapshot receipt. An interrupted write, copy fault or source mutation must retain the partial destination and failure evidence, publish no accepted receipt, and make normal reuse refuse. Explicit recovery can use only a fresh absent destination and must preserve the old one.

The guarded root recorder must apply the already-qualified early receipt reservation before querying tools, allocating artifacts or extracting source. Existing C025 receipt or reservation must refuse without invoking a test/provisioning body. Focused plain-file controls should prove actual externally visible refusal and retained bytes, using synthetic source objects/cache files rather than damaging the live cache. Required controls include wrong commit/blob, current-source disagreement, absent build/embedded control, unexpected manifest dependency, destination collision/alias, partial writes and mutation during extraction. The source extractor's actual Git subprocesses belong to the root-owned accepted extraction; this reviewer may inspect source only.

## Review state

Concrete helper, tests, guarded recorder, declaration and retained-data reader/validator are pending review. Source acceptance will apply only to the bounded provisioning slice, with no claim of portable tooling, compiler reproduction, numerical parity or performance.

## Final source acceptance

`C025_SOURCE_PROTOCOL_ACCEPTED`

The concrete provisioner authenticates the raw Git commit object against the exact pin, authenticates every raw tree/blob object, walks complete directory membership for the fixed twenty-file allowlist, and requires ordinary Git mode100644. It checks file/reparse types, expected byte extents and current physical cache bytes. The original package, lock, Cargo configuration and toolchain declarations must match their audited structures exactly, including absence of new dependency/override tables. Embedded math and build-input declarations remain in the closure. A supplied snapshot with detached bytes, missing/reordered members or incomplete/extraneous tree proof cannot reach extraction.

The guarded recorder claims the C024 reservation before review/HEAD/tool/cache work or artifact allocation. It freezes the helper/tests/recorder/validator/declaration/proposal/shared guard, original compiler manifest/lock and review snapshot. It binds inherited C023/C024 source and durable evidence before/after. It invokes resolved Python and Git executables and binds their path/version/hash identities; the provisioner's Git resolution is lazy and uses an absolute executable path. No compiler, Cargo, LLVM audio tool or native module is imported or executed by the producing body.

Source review corrected a premature pending PASS interpretation before execution. The pending record now has explicit PENDING status, the complete publication candidate is unaccepted by filename, and only the exclusively linked terminal `source-receipt.json` grants acceptance. Source/output/temporary bytes are rechecked before final publication. Copy/write/source-mutation failures retain partial destinations and cannot normally reuse them; recovery uses another absent destination. Failure to remove declared temporaries after a valid terminal publication is permitted only with their exact status/content retained. This is cooperative owned-namespace admission, not exclusion of uncooperative writers or proof of crash-atomic filesystem behavior.

Twenty-eight focused standard-library controls exercise exact raw membership and wrong HEAD/commit/tree/blob/mode, mutable cache mismatch/missing inputs, unexpected dependency/config/toolchain/build/embedded controls, spaces and unchanged cache on successful extraction, before/during-copy mutation, malformed snapshot membership, occupied/traversal/alias/reparse destinations, copy/tamper/extra-file faults, pending/candidate/publication/collision/cleanup outcomes, fresh recovery preserving old partial bytes, lazy absolute Git invocation and side-effect-free import. Reparse/alias inspection is simulated and does not close C024's actual Windows symlink privilege gap. Two pre-execution mutation tests were aligned with the newly added byte-extent refusal, preserving their no-acceptance criteria. No controls have yet run.

The independently implemented validator imports no producer. It reconstructs raw Git object identity and per-path membership, compares all twenty current cache/output files, closes source/archive/attempt/history populations and final entry/receipt identity, and requires the exact twenty-eight source-declared control IDs with zero failures/errors/skips. The captured first stdout JSON agrees with the structured control record. Pending/candidate records never grant acceptance and optional retained temporaries have declared contents. Optional Git/independent-review checks are read-only.

| Final reviewed source | SHA-256 |
| --- | --- |
| `scripts/campaign_entry.py` | `07f8b30e9d89b212174ac719d014ea6c23bb9d8d0db2f1547d2ee0838c9ef0d1` |
| `scripts/provision_frontend.py` | `031c240695d71990280b16f009a395827dd0364cfe730b546d54f2d281bd909d` |
| `tests/frontend_provision.py` | `cdaa1bc3669765960ad2976ff24784bc479701ad1966da058952f0169a152baa` |
| `scripts/record_c025.py` | `8806e39103c06a2eb73621646c623708b9fe37cc872f8d52c4e86a06b7ed3aec` |
| `scripts/validate_c025.py` | `cf086a6871aea0b0da8efebdd80dd3f00693c6fd4c02b7644c5f2eedfae0a147` |
| `docs/development/C025/EXPERIMENT.md` | `bcb4986440c627e14875df0dd0207df7a7842da82ac98ef67b81e459a3bc0f36` |
| `docs/development/C025/PROPOSAL.md` | `c2539341f610e14a975c5752d1d6d1a882b0f137c18eb7483cc10ab44071e438` |
| Original `Cargo.toml` | `320be9af8d9eef3e0a56f0c10f8201896c3fb26162d5b5a2d783672c1f673f73` |
| Original `Cargo.lock` | `af233c6a7b20ee77effd96ae5234519272be25b8f60fde73612a5ceb9db0938e` |

These exact bytes are accepted for root-owned frozen controls and one real source extraction after those controls pass. The reviewer has executed no tests, source extraction, build/compiler/native work or campaign script. Retained-data acceptance remains pending. Original compiler manifest/pin/interfaces/defaults/backends, active MusicalQLang integration worktree and KEEL stay unchanged; source provisioning does not demonstrate compiler or audio reproduction.

## Independent retained-data acceptance

`C025_INDEPENDENT_RETAINED_REVIEW_PASS`

The separately authored `evidence/independent_reader.py` was retained and hashed before executing. It imports no producer and invokes no subprocess, extraction, test, compiler or audio module. Its first retained-data run passes without repair. Only the root executed the frozen twenty-eight provisioning controls and one real cache extraction.

Independent reads reconstruct the exact Git commit object against pin `63963bbcaf10b6cf01e1df1909239981d4a192a1`, all five authenticated directory trees, and all twenty regular-mode blob memberships. Every cache/output file agrees with the raw object identity, byte extent and SHA-256. The snapshot contains 299,858 source bytes. The original frontend manifest remains the audited dependency-free package; the original compiler manifest/lock remain exact and still name the unchanged frontend Git pin. This is source authentication and availability, without compiler/build or numerical reproduction.

The review closes ten frozen source/review identities and archives, 178 inherited C023/C024 source identities, 48 unchanged durable predecessor files, and the exact 37-file attempt population. It verifies the final reservation token/home, PUBLISHED outcome and qualification receipt SHA independently of attempt hashes. The control report, first captured stdout JSON, all twenty-eight source-declared IDs in captured unittest stderr, zero failures/errors/skips and command exit 0 agree. Actual recorded Python/Git executable hashes agree with current files. The complete independent receipt binds 287 distinct immutable identities, including its own archived reader source and all twenty currently consumed cache files. No failed qualification, fresh extraction or unit-test rerun was required.

| Retained identity | SHA-256 |
| --- | --- |
| Qualification validation | `87d145fe68f68f4ea691b268585f665d161e473512bcb6e46de3f89c7cf0a42b` |
| Accepted source snapshot receipt | `375db093e3e70bb2ac34ab7f1edf7d2e98137e8477d5b96eaf9482557f520fa1` |
| Independent reader retained before use | `519d8c06537b956d1779b75b85ccffe7e598077f45ca50cc1e15053710f775f9` |
| Independent receipt | `d0b2b171a2e45d589fd0ff072c81e08cfd6f7a5afe3da4af86d2d496d3f7080e` |
| Retained independent-reader completion log | `1fa28a138aa5aa0b0d8571c674c1a0669adde72745f0d9f9e176f2d93476544f` |

Provisioning controls use synthetic Git/cache data and simulated reparse/alias inspection. Their success does not demonstrate physical Windows link privilege or close C024's explicitly unavailable broken-symlink control. The real output's file types, canonical cache/destination and terminal-only receipt are checked separately. The guard covers cooperative owned namespaces; crash durability and uncooperative mutation are broader claims not established here.

C025 completes the pinned source-provisioning prerequisite. M0 still needs the separately declared two-checkout compiler reproduction and broader toolchain/SDK provisioning evidence. No compiler/backend/frontend/interface/default/pin/KEEL change, numerical acceptance or performance conclusion follows. C023's quiet rejection and zero timing pairs remain unchanged.
