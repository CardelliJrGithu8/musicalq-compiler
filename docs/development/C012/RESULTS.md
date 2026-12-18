# C012 results: opt-in public event exports

Attempt 01 passes the frozen execution gate on the current Windows x64 machine, with Rust 1.90.0, Clang/LLD 22.1.8 and frontend revision `63963bbcaf10b6cf01e1df1909239981d4a192a1`. `build --abi public --public-events on` emits the optional pair from our own native encoder or LLVM adapter. The pinned host's direct event and single-slice in-place APIs now execute against compiler-owned modules. Default internal and six-export public artifacts reproduce all inherited bytes; no upstream production fallback is used.

[Independent post-execution review](INDEPENDENT_REVIEW.md) accepts the selected scope with no material blocker. The reviewer independently decoded all thirteen event images and four event COFF cases. Root's separate retained-byte audit has also passed all 26 processing functions. Neither post-execution inspection runs compiler or generated code.

| Frozen gate | Retained result |
|---|---|
| Locked offline release suite | 84 tests; positive groups `[10,8,13,8,8,4,1,1,6,8,9,8]` |
| Complete accepted C011 byte reproduction | 743 files: 454 `.bin` and 289 `.dll`, including descriptors and external comparator images |
| Event API builds | Four independent fixture families through Native and LLVM O0/O3: twelve actual builds |
| Event CLI route | One actual Native build of the fresh frozen source; complete DLL equals API bytes and executes against the same oracle |
| Event encoding | Four cases compare full text/unwind and all six resolved `.pdata` relocations with trusted assembly; retained ordinary objects/bytes verify the unchanged native prefix |
| Eight-export PE boundary | Thirteen images, distinct executable exports, timestamp zero, no entry point/imports, both processing unwind records, no helper calls |
| Actual instruction/unwind agreement | Separate raw byte inspection of both functions in all images, including GP pushes and XMM save/restore slots |
| Inherited compatibility checks | Ten six-export compiler images, four ordinary encoder cases, twelve external builds, eighteen external PE records and three object derivations remain mandatory and pass |
| Historical integrity | C003-C011 validators pass; 193 prior evidence files remain exact |
| Current provenance | 105 frozen source/review bindings and 3,904 artifact/source/archive hashes; exact source bytes archived before building and the producing CLI retained |

Actual event-processing stack frames are:

| Fixture | Native | LLVM O0 | LLVM O3 |
|---|---:|---:|---:|
| C010 effect | 152 | 328 | 136 |
| C010 typed voices/rest | 520 | 1112 | 728 |
| C011 no-input generator | 200 | 456 | 232 |
| Fresh C012 effect | 216 | 472 | 248 |

The CLI repeats the fresh Native image. Its ordinary processing frame is 184 bytes; its event frame is 216. The maximum selected frame is 1,112 bytes, strictly below 4,096. Native bookkeeping adds 32 bytes to the original fixed context frame. Actual LLVM spills are inspected independently rather than inferred from the native formula. These structural observations establish no timing or callback deadline.

The event query writes `[1,20,12,4,4096]` and preserves trailing canaries. Complete immutable lists are validated before any parameter, persistent state, output or FP-environment mutation. Coincident events retain list order and apply before their sample. Raw precedence is header 1, frames 2, events 4, buffers 3; host wrappers can perform slice admission before raw calls. Zero count ignores the event pointer, and zero frames accepts only zero count. Nonempty storage must be aligned, have a complete canonical extent and avoid state/output; read-only input overlap is admitted.

The independent effect, typed voice/rest, no-input and fresh rational timelines match every prescribed audio and state/parameter word through direct, in-place and explicit-splitter routes. Whole, one-frame and irregular partitions including zero calls pass. Tests cover three rates including both endpoints, 4,096 frames/events and 4,097 rejection, late-list errors with no prior mutation, lifecycle/reprepare/reset/release, corrupt headers, placement/extent/alias negatives, oversized-query canaries, exact exceptional parameter transport and ignored generator input. All six frozen caller MXCSR words are restored completely, including matching control bits with sticky flags. These bit-transport witnesses make no arbitrary NaN-arithmetic claim.

Unsupported public allocated strategy, delays, over-bound layouts and event requests outside public build reject explicitly. A 4,072-byte ordinary layout whose event frame would be 4,104 fails offline before output directory creation. Default public emission remains six exports. Native event modules and four encoding fixtures retain the exact ordinary six-function text prefix; all 743 complete inherited binaries reproduce accepted C011 bytes.

No C012 execution attempt was rejected or repeated. All prior failures and historical compiler executables remain preserved. Frozen protocol, words, counts, bounds and tool flags were not relaxed after execution. The producing CLI, exact pre-execution source copies, logs, images and hash bindings remain retained.

This establishes selected immutable-event compatibility for the admitted scalar subset. Concurrent mutation semantics, mapped-memory recovery, delays, broader language parity, performance, hard realtime, listening, native DAW/KEEL and cross-platform behavior remain unverified. The next admission question is whether private storage compaction can support a concrete presently rejected audio workload without weakening exact semantics or the helper-free frame bound.

[Execution record](evidence/validation.json), SHA-256 `bd7ce31b5664588973834561ddcbc494cd091f8d339049ed1a60a74cc02c5ad1`; [root raw byte audit](evidence/root-pe-check.json), [inspection source](evidence/root_pe_audit.py), [protocol](EXPERIMENT.md) and [independent review](INDEPENDENT_REVIEW.md).

[Local delivery record](evidence/delivery.json) binds code checkpoint `4d78d907c08d27e33e1d811b18dd29efd0247f9b`, the independent review, immutable execution record and later raw PE inspection hashes. The code checkpoint passes `validate_c012.py --check-git-head`; this delivery note is a documentation follow-up.
