# C010 public-host contract audit

Author: `/root/c010_contract_audit`, separate from compiler and test authors. Date: 2026-10-02. Status: `SOURCE_AUDITED`; execution acceptance remains pending the declared C010 experiment. This audit did not build, test, load or execute either compiler, modify the language checkout, or treat upstream campaigns as local proof.

The exact language object inspected is `63963bbcaf10b6cf01e1df1909239981d4a192a1`, tree `588297c4c8a021832e92efc1ecd4d108316b4e1f`. All upstream reads used `git -c safe.directory=... -C ... show <exact-revision>:<path>` and never used its advancing working tree as the contract. The compiler inspection is the accepted C009 implementation at the start of C010; new bridge code requires its own review.

## Source bindings

SHA-256 values are over original bytes, including original line endings. Upstream values bind exact Git blobs; compiler values bind the inspection snapshot, rather than promising that later C010 additions cannot change those files.

| Repository | File | SHA-256 |
|---|---|---|
| Pinned language | `src/lib.rs` | `6970ca3cbae4a7b6277b6dc5ccb4626cacc69ec41db87d90e04a882da7e2ddc0` |
| Pinned language | `src/host.rs` | `66c7d0106208e032ffbc9c42f25d911288dd16d7a8b61e423da1565e23994da1` |
| Pinned language | `src/backend.rs` | `5bf2525cdb4a7d6112235df4c0a08d636aca17de87b881c2f5dfc4712f852711` |
| Pinned language | `src/ir.rs` | `6043ca78817af5d6467d6cb57b7196547512dd02b43f0672bbde27542e11ec8e` |
| Compiler | `src/lib.rs` | `545d846a3001c2bb31b17cb187dd769e69c7f9d25a5add8e9cda515a8bfa49c6` |
| Compiler | `src/module.rs` | `79c95657b235e36c7fa56932794efcb57e1ca5ecbff9d55ab88a1b429651b5a9` |
| Compiler | `src/host.rs` | `ead833d053504ad741a00ea308905d630ccdba010d1a8c3f3c40efa9dacbf712` |
| Compiler | `src/plan.rs` | `e7a8794c15e1f7e645e51ca07998f171de71dbfd8487c66ff219583e0cf19cfb` |
| Compiler | `src/artifact.rs` | `39cbca3d5b03c992f1c5e40189dc695fe9af202512334416e72a1c5534448303` |

## Export and storage contracts

Pinned `src/host.rs` declares these exact C signatures. `StateOp` is shared by reset and release. All return signed i32 status values.

```rust
type Query = unsafe extern "C" fn(*mut Requirements, u32) -> i32;
type QueryEvents = unsafe extern "C" fn(*mut EventRequirements, u32) -> i32;
type Prepare = unsafe extern "C" fn(*mut u32, u32, f32, u32) -> i32;
type StateOp = unsafe extern "C" fn(*mut u32) -> i32;
type SetParam = unsafe extern "C" fn(*mut u32, u32, f32) -> i32;
type Process = unsafe extern "C" fn(*mut u32, *const f32, *mut f32, u32) -> i32;
type ProcessEvents = unsafe extern "C" fn(
    *mut u32, *const f32, *mut f32, u32, *const Event, u32
) -> i32;
```

The six mandatory exports are `aud_query`, `aud_prepare`, `aud_reset`, `aud_release`, `aud_set_param`, `aud_process`. `aud_query_events` and `aud_process_events` form one optional pair: the loader rejects a module that exports only one. Their presence is discovered at load time, not inferred from the filename or metadata JSON.

`Requirements` is repr(C), 48 bytes, alignment 4, comprising twelve u32 words in order: `abi_version`, `struct_size`, `state_bytes`, `state_align`, `parameter_count`, `input_count`, `output_count`, `max_frames`, `latency_frames`, `scratch_bytes`, `minimum_sample_rate`, `maximum_sample_rate`. Generated values are `[1,48,Program::state_bytes(),4,params.len(),has_input,1,4096,0,0,8000,192000]` (pinned `backend.rs:780-797`). The loader checks these policy fields and bounded state/parameter counts before accepting the module.

`Event` is repr(C), 12 bytes, alignment 4, fields `offset: u32`, `index: u32`, `value: f32`. `EventRequirements` is repr(C), 20 bytes, alignment 4, five u32 fields `version`, `struct_size`, `event_size`, `event_align`, `capacity`; the emitted values are `[1,20,12,4,4096]` (`backend.rs:733-740`). The language host accepts advertised capacities 1 through 4096.

For the C010 no-delay subset, public memory contains four header words followed by persistent state words in `Program.states` order, then parameter words in `Program.params` order. Word 0 is magic `1096107009`, word 1 prepared frame capacity, word 2 sample-rate bits, and word 3 layout fingerprint. State slot k is at `4+k`; parameter slot k is at `4+states.len()+k`. `Program::state_bytes()` is `16+4*(states.len()+params.len())` (`ir.rs:224-239`). F32 and I32 slots preserve their raw 32-bit representation; Bool writes are canonical 0/1. Delays add a fifth exact-size header word, write indices and rings, but are outside the compiler subset and this proposed comparison.

Compiler mq exports have a different contract: `mq_query_v1() -> *const u8`, `mq_tick_v1(*mut u32,*const f32,f32,f32) -> f32`, and `mq_process_v1(*mut u32,*const f32,*const BlockV1) -> ()`. `BlockV1` fields are input pointer, output pointer, u32 frames and f32 sample rate. Prepared compiler memory is persistent state followed by per-node scratch plus two MXCSR words; parameters are a separate allocation. The generated mq kernels are trusted low-level entry points; validation and event splitting occur in `host::Instance`. Renaming exports cannot reconcile signatures, storage, checks or lifecycle.

## Identity: exact admission versus layout fingerprint

Public `backend::module_identity`, lines 144-185, calculates a 32-bit tag whose upper twelve bits encode total public words (less than 4096 for no-delay programs) and lower twenty bits are `(h ^ (h >> 20)) & 0xfffff`. h uses FNV-1a, seed `0x811c9dc5`, wrapping multiplier `0x01000193`, over processor-name bytes; `[has_input,0]`; each ordered state name followed by its type byte (F32=1, I32=2, Bool=3); byte 0xff; each ordered parameter name followed by zero. Delay names/capacities follow byte 0xfe when present. Slot owner strings are not independently fed. Defaults, expression operations, literals, output index, commit values/order, voice metadata and source spans are absent.

Thus equal public fingerprints do not establish equal programs: unchanged names/kinds/counts with changed executable operations or defaults produce the same fingerprint, and a twenty-bit hash also permits collisions. `Instance::check_identity(&Program,&Path)` compares prepared word 3 and, for delay programs, the exact-size word. It is useful as a layout check, never semantic authenticity. A comparator must also bind source/Program/build artifacts and verify explicit layout/default/kind/index mappings offline.

Compiler `module::descriptor` has a 64-byte policy header plus complete canonical Plan identity bytes. The loader compares the entire header and then the complete expected identity. Instruction tags/operands, literal/default bits, typed state kinds and ordered commit pairs are covered; source names/spans are excluded. C010 must preserve this stronger exact admission. It must not substitute the public fingerprint for descriptor equality or label layout acceptance as semantic identity.

## Preparation, reset, release and safe host lifetime

Public `aud_prepare` rejects invalid state pointer placement/alignment, insufficient supplied size, rate outside inclusive 8000-192000, and max_frames outside 1-4096 with status 1 before writing (`backend.rs:799-815`). Its rate check uses the monotone positive-f32 bit interval, avoiding an MXCSR-dependent comparison. On success it writes all header words and resets all persistent state and parameter defaults. Calling prepare again is therefore a full reinitialization with new valid rate/capacity. Rejected preparation leaves the previous prepared memory intact.

Public `aud_reset` first checks valid prepared magic/fingerprint, then resets states (and delays if present) while retaining current parameters, rate and frame capacity. `aud_release` first checks the same header and then writes only word 0=0. After successful release, reset, set_param, process and repeated release reject with status 1 before their writes; a valid prepare can reactivate that same memory. `aud_set_param` permits every f32 payload, checks the prepared header first, then rejects an index outside params with status 2 before writing.

`musicalqlang::host::Module::load` is unsafe because it loads trusted native code. `Module::instance(rate,frames)` allocates public memory and calls prepare. The returned `Instance<'a>` borrows the Module; its Drop calls release, and Module Drop unloads the DLL. Keep the Module in an outer scope, and instances inside it. Do not put a borrowed Instance beside its owner in a self-referential struct. Safe methods expose process, in-place process, event/in-place event process, splitting process, set_param, reset, prepare, `state_bits()` (the entire header/state/parameter memory), and check_identity. `exports()` and `raw_state()` support separately declared unsafe raw-status witnesses.

Compiler `Instance` owns its module and allocations; reset only restores persistent defaults; reprepare validates before mutation and then clears scratch and restores state plus parameter defaults. Drop unloads the DLL; there is no public release/magic lifecycle. Those are intentional observable boundary differences, rather than a reason to add aud lifecycle to mq kernels in this slice.

## Event, buffer and rejection rules

For public raw processing, status precedence is prepared state (1), invalid frame count/capacity (2), invalid event list (4, for events export), then invalid nonempty buffers (3). Frame zero with no events succeeds without touching buffers/state or switching MXCSR; a nonempty event list on zero frames rejects because every offset must be less than frames. Public invalid-events checks run before applying any event or writing any output/state/parameter. All event offsets are nondecreasing and strictly below frames, all indices are in range, and capacity is at most 4096. Equal-offset events apply in supplied order before that frame. f32 event values, including selected exceptional payloads, are not restricted.

Public pointer checks cover non-nullness, alignment 4 and a user-address range (0x10000 through less than 0x800000000000), with arithmetic overflow and state/buffer overlap checks. Input and output may be identical or disjoint, but partial overlap rejects. Event memory cannot overlap state or output. These placement checks do not prove arbitrary addresses are mapped/readable; only use allocated, correctly sized test memory for raw witnesses. Zero-frame success follows the state guard, so released/unprepared state still rejects.

The public safe wrappers reject too many frames with 2 and absent/wrong-length required input with 3. Event wrappers return 1 if the optional extension is absent; they do not automatically call the splitter. The splitter preflights frame bounds, all events (using global capacity 4096), and required input before it calls set_param/process on segments. Empty events plus zero output succeeds. It has the same coincident-event order, but separate segment calls create separate FP windows.

Compiler checked-host preflight returns `ProcessError::InvalidBuffers` or `InvalidEvents`, rather than aud numeric statuses; it validates buffers first. Its event capacity is 1024. A paired comparison should use events within the intersection of capacities, then assert each host's own rejection statuses and unchanged memory/output separately. Do not demand identical precedence for calls violating more than one rule or silently raise mq capacity. Valid equal-offset order, offset bounds, in-place/disjoint behavior, frame capacity and inclusive rate bounds can share independent expectations.

## Numeric policy and allowed MXCSR differences

Both runtime paths install masked exceptions, nearest-even, DAZ and FTZ controls `0x9fc0`. Wrapping i32 arithmetic, signed comparisons, source grouping and eager Select semantics are shared. Compare exact bits for non-NaN arithmetic and selected values; classify arithmetic NaNs according to the existing declared policy, without masking selected NaN payload differences. The external public lowering folds constants on a clone (`backend.rs:768-775`) and uses its own LLVM scheduling. That difference makes it a useful comparator but also means public output cannot be the sole oracle. Keep independent rational/exact lattice expectations.

Public `fp_enter` computes `fpcontrol = fpold & !0x3f` and switches only when controls differ from `0x9fc0`; `fp_leave` restores the full saved word only if a switch occurred (`backend.rs:262-267`). If the caller controls already match, public arithmetic may accumulate sticky exception flags. Compiler mq paths always restore the complete caller word on normal return, including sticky flags. Paired tests should assert unchanged control bits for both; complete mq restoration for all caller modes; complete aud restoration for nonmatching controls; and permit flag accumulation in aud for matching controls. Empty/rejected calls perform no processing FP window and should retain the whole word. This allowed difference does not relax mq's existing restoration gate.

## External build API and smallest sound bridge

The language exports `compile(source,&entry)` returning the original `ir::Program`; `Plan::lower(&Program)` already lowers that raw Program in this compiler. Retain it offline once and verify name/index/kind/default correspondence before discarding executable metadata. The smallest bridge is a test/comparison helper retaining the Program and Plan, with no new production code-generation backend and no aud fallback when a compiler build fails.

Public `backend::Backend::build(&self,&Program,&Path,&str,u8,bool) -> Result<Artifacts,String>` is implemented by `Llvm` and `LlvmPerFrame` (`backend.rs:44-80,533-562`). `build_requiring(...,require_events:bool)` is public on both. Builds accept opt 0 or 3 and Windows x64, require pinned Clang/LLD 22.1.8, use their own strict flags/audits, and optionally link. Artifacts expose original/optimized IR, assembly, object, optional library, maximum_stack_bytes, actual lowering, event_extension and fallback reasons. Record the actual returned configuration rather than labeling it by the requested preference.

`Llvm` attempts hoisted+events, per-frame+events, then per-frame without events; `LlvmPerFrame` attempts per-frame+events then without events. Dropping events is eligible only when the final stack failure was aud_process_events and require_events is false. Other errors stop. These are external comparator decisions, never permission for this compiler to fall back to the language backend. Use fresh attempt/case directories because the public builder deletes stale artifacts with the same base name.

A bounded first campaign can execute an F32 effect and a typed voice/rest fixture with common independently specified inputs, events, outputs, state and parameter expectations. Build public LLVM O0/O3 through both requested lowering modes and mq scratch/allocated/LLVM O0/O3, and explicitly record public fallback if it occurs. For no-delay state comparison, compare public words `[4..4+states.len()]` with mq state and the following parameter words with mq parameter bits; assert public header separately and leave mq scratch out of equality. Preserve exact Program slot order and complete kind/default/name mapping. Check default preparation, reset retaining parameters, valid/invalid reprepare, rate endpoints, zero calls, capacity boundaries, disjoint/in-place buffers, coincident events, per-block partitions, raw aud release/reactivation and unchanged canaries after rejection. Release is a public-only lifecycle witness; mq Drop remains its own lifetime behavior.

Two fixtures and finite caller modes establish selected cooperation requirements, not a public-export implementation, all-language compatibility, DAW/KEEL host integration, cross-platform proof or performance. No source-inspection blocker was found for this bounded bridge.

## Practical blockers and scope decisions

The optional-extension absence path needs precise labeling. Calling `process_events_by_splitting` on an ordinary eight-export module verifies the splitter algorithm, but does not verify a genuinely absent extension or the loader's half-extension rejection. Public build_requiring cannot force a simple six-export module: its normal first attempts emit events, and absence requires a qualifying stack-limit fallback. A real absence/half-pair loader witness requires a separately declared six-/seven-export fixture or a predeclared stack-pressure source whose actual build reports that fallback. If the campaign uses only the splitter on event-enabled modules, report extension absence as unverified; do not invent absence by ignoring discovered exports.

A bounded loader fixture can derive a separate object from an already audited eight-export public object, remove only its `.drectve` section, and re-link with six mandatory exports or those six plus one event export. Supplying six explicit `/export` options to the original object does not restrict its additional dllexport directives: LLD 22.1.8 separately appends exports parsed from `.drectve`. [Pinned LLD source](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.8/lld/COFF/Driver.cpp) supports that reading; [LLVM 22 objcopy documentation](https://releases.llvm.org/22.1.0/docs/CommandGuide/llvm-objcopy.html#cmdoption-llvm-objcopy-remove-section) documents named-section removal. This is a declared loader fixture, never a claim that the original public build chose an eventless stack fallback.

Bind original and derived object bytes and command records; check unchanged executable/constant/unwind section contents and preserved resolved relocation targets, accounting for COFF section/symbol renumbering; inspect the actual derived PE exports, absence of imports, architecture and unwind. Do not claim an unchanged upstream image-audit acceptance for the derived export subset: pinned `backend::audit_image` at lines 1243-1247 requires every unwind entry to begin at a listed exported function. If hidden event functions remain in `.text`/`.pdata`, the valid derived image can intentionally fail that stricter export-only rule. Keep the original eight-export image's upstream audit intact and independently verify all retained derived unwind entries. Root/test author own implementation and execution of this construction; this source audit does not certify produced fixture bytes.

The contract auditor subsequently authored `scripts/cooperation_artifacts.py` for that independent structural check. Its COFF path checks original/derived hashes, exactly one removed `.drectve`, every other section's content/properties, primary/section-aux symbol semantics and normalized relocation targets. Its PE path checks exact six/seven/eight export contracts, backed executable RVAs, import absence and ordered valid retained runtime-function/unwind records, including hidden event functions. It accepts only the already audited v1/no-handler/no-frame-register unwind subset and 4096-byte stack bound, rather than acting as a general Windows loader. The original public eight-export DLL remains unchanged: its bound `/Brepro` command and reproducible-build debug marker permit a content-derived timestamp; derived six/seven export modules require literal timestamp zero. Format fields and unwind-code layout were checked against [Microsoft's PE/COFF specification](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format) and [x64 exception-handling specification](https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64?view=msvc-170). Only Python AST syntax was checked before source freeze; native execution and retained artifact acceptance still belong to the separately reviewed experiment.

Public state and requirements expose no full semantic identity, state-kind table or parameter-name table. Retaining the original Program offline is necessary; exporting a production adapter without it would need a new public metadata/layout decision. The upstream host and backend can be called through the already pinned Rust dependency in tests; no copying or upstream mutation is required. Raw pointer guards are not a native-code sandbox. The existing exact mq descriptor and trust boundary remain intact.
