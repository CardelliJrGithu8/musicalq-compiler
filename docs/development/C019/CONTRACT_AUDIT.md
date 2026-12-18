# C019 public object diagnostic contract audit

This change explains the existing pre-link rejection using retained object bytes. It does not change generated IR, machine bytes, numerical policy, the no-call/no-import gates, or the exclusive 4,096-byte stack limit. Rejected objects remain unlinked and unloaded. A structured report must distinguish facts it decoded from unavailable evidence; the report cannot grant admission.

## Primary format sources

[Microsoft PE/COFF format](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format), checked 2026-10-07, defines the standard AMD64 object header, section-relative relocations, and symbol/string tables. Symbols occupy 18 bytes; auxiliary entries belong to the preceding primary symbol. Unknown auxiliary interpretations are skipped. A relocation must address a primary symbol. Long symbol names use string-table offsets; long section names use `/` followed by a decimal offset. String-table size includes its four-byte length. Section numbers are one-based and signed; undefined symbols with nonzero values are common symbols. AMD64 `ADDR32NB` is type 3; `REL32` is type 4. Uninitialized sections can lack raw backing. These rules support a bounded standard-object reader; BigObj and extended relocation counts can be explicitly unsupported.

[Microsoft x64 exception handling](https://learn.microsoft.com/en-us/cpp/build/exception-handling-x64?view=msvc-170), checked 2026-10-07, describes three-word runtime-function records and version-1 unwind data. Unwind slots appear in descending prolog-offset order; some operations consume extra slots. `PUSH_NONVOL` consumes eight stack bytes. `ALLOC_SMALL` allocates `info*8+8`; the two `ALLOC_LARGE` forms use scaled 16-bit or unscaled 32-bit sizes. Register saves refer to storage in an existing allocation. Unwind declarations describe stack-pointer effects and save locations; interpreting them does not independently establish actual machine prolog, epilog, or every-return behavior. Handlers, chains, frame pointers and unsupported operations must not receive invented fixed-frame totals.

## Retained negative controls

Read-only Python inspected the following original COFF bytes without invoking a compiler, assembler, disassembler, linker, evaluator, generated DLL, or old script main. Hashes and facts below were checked directly on 2026-10-07.

| Control | Retained object | SHA-256 |
| --- | --- | --- |
| True lifecycle helper | `artifacts/development-C015/attempt-02/regression/public-ssa/poly/ssa-O3-ordinary/public-llvm.obj` | `91b6186607841f24f746f01e791731dcd0aae3b951055a194f50c7da6fdde994` |
| True ordinary probe | `artifacts/development-C016/attempt-01/regression/public-literals/poly/interned-O0-ordinary/public-llvm.obj` | `923cfce99ba018764c1aea096138ac48047c141e222d83daf4df2481282f72c8` |
| True event probes | `artifacts/development-C016/attempt-01/regression/public-literals/poly/interned-O0-events/public-llvm.obj` | `adcd81d287656c2547c0d3a80e8608b2ac19654d32d5f0dbd5185e86b78b6158` |

The C015 object has `.text` relocation offset `0x104` (260), type `AMD64_REL32`, preceded by byte `E8`, naming `memset` with value 0, section 0 and external storage class 2. It falls within the `aud_prepare` runtime-function range `[96,371)`. Prepare's unwind declares 40 allocation bytes plus 16 push bytes, total 56. Processing declares 2,152 allocation bytes plus 64 push bytes, total 2,216. Its rejection therefore supplies a helper control independent of an oversized processing frame. No DLL exists for that rejected build.

The C016 ordinary object has the same relocation/opcode form at `.text+0x9f2`, naming undefined external `__chkstk`, in `aud_process` range `[2528,39668)`. Its unwind declares 4,840 allocation bytes plus 64 push bytes, total 4,904. The event object contains two probe references: this ordinary process reference and `.text+0x9ba2` in `aud_process_events` range `[39824,77819)`. The event process declares 4,936 allocation bytes plus 64 push bytes, total 5,000. Both objects remain rejected, with no DLL.

These are raw opcode/relocation correspondences. Treating each as an actual decoded call additionally needs agreement with an instruction boundary from the retained decoding. Byte `E8` alone can occur inside another instruction's operands. Probe names alone likewise do not prove calls; defined/internal symbols, common symbols, non-call relocations and indirect calls must remain distinct. Exact routine correspondence additionally requires the stored REL32 displacement addend to be zero. A nonzero addend refers to symbol plus addend; preserve its symbol/relocation but classify the call as unresolved. All selected raw probe/helper controls have zero addends.

## Bounded implementation requirements

Use checked offsets, multiplication, additions and slices for every table and payload; reject malformed strings, truncation, auxiliary-index relocations, ambiguous relocation locations, and unsupported object forms. Keep section identity by index because LLVM emits repeated `.rdata` names. Accept empty or unbacked BSS without interpreting it as executable evidence. Never infer a call merely by searching raw bytes for `E8` or a symbol name.

LLVM's retained `.pdata` words have `ADDR32NB` relocations to section symbols plus stored 32-bit addends. The native writer in `src/native_public.rs::coff` instead targets function, end and unwind labels. Support both by resolving section index plus symbol value plus addend. Begin and end must share a backed executable section, with begin less than end and end allowed to equal its size. Unwind targets must be backed nonexecutable data. Require one unambiguous relocation for each runtime-function word. Processing ownership should match the exact exported function start, rather than a nearest-symbol guess.

For supported fixed frames, keep allocation bytes, push bytes and their checked sum separate. Do not add GP/XMM save widths again. Report the sum as an **unwind-declared extent**, separately from the compiler's private-context estimate and public state size. Bound-check each multi-slot operand, prolog offset, save location and record extent. Unsupported/invalid unwind must report unavailable or invalid evidence, never zero or a valid small frame.

Every decoded direct or indirect call still fails the existing gate, even when target classification is unknown. Useful categories are proven probe correspondence, other external target correspondence, internal target correspondence and unresolved/indirect decoded call. A diagnostic parser error must preserve rejection and retained artifacts; it cannot authorize linking. Keep the linked PE export/import/unwind checks and independent machine prolog/epilog/return verification.

The C018 pointer option and C017 tick policy stay explicit and default-off. A larger context estimate is not proof of a probe, and an improved error message is not evidence of faster compilation, faster DSP, DAW compatibility or listening quality.
