# C016 bounded acceptance witnesses (declared before execution)

This protocol and the new expectations are authored without executing a C016
compiler, assembler, evaluator, test or generated module. The intervention is
explicit `--abi public --backend llvm --public-storage ssa --llvm-literals
interned`. Keep the C015 physical context, public layout, lifecycle attributes,
guards and event contract exact. Interning compares raw u32 words and chooses
the first source occurrence. It changes only opaque block literal setup and
references to those literal values; every arithmetic operation remains ordered.

## Population and unchanged defaults

Four tests add three matrices: short, payload and Poly. Try LLVM O0/O3 ordinary
and event modules in every matrix. All four short and all four payload images
are mandatory; both Poly O3 images are mandatory. Poly O0 is diagnostic and may
reject only for the existing actual helper/stack-probe gate before DLL link or
load. One actual short O3 event CLI image is mandatory. This yields 13 candidate
objects, 11 through 13 loaded DLLs and 17 through 20 processing functions,
depending on the two predeclared Poly O0 outcomes. There are no extra legacy
generated matrices, fabricated pressure workloads or timing claims.

The 99 inherited tests retain their complete binary comparison. The sole
obsolete C015 rejection input changes from SSA+Interned to Legacy+Interned;
that combination remains unsupported. No inherited expected numerical word or
generated Legacy/default/compact/internal artifact is changed. Existing public
emitter entry points must equal explicit Legacy literal emission byte for byte.

## Independent typed short recurrence

Reuse exact C014 `held-out.aud`, SHA-256
`ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189`.
Require exact equality with the existing reduction of C013 `held-out.aud`,
SHA-256 `cd5c23f336d96ed1757474c00fbea23dffc7ea443ac803f342e6328d69ab8dd1`:
retain the prefix through `restored7`, omit `half8` through `restored299`, and
change only `held <- restored299` to `held <- restored7` in the retained commits.

Use the unchanged independent C013 manifest, SHA-256
`4d44ba4a1ac5adb11c1aba3c1ccf067d26e2f96902935f7be904084495bd5ac0`,
and existing Rust transcription for every output/state/parameter word. Nonzero
frozen inputs have exponent fields 125 through 127. Halving and doubling shifts
their exponent down and back exactly, while negative zero stays negative zero.
The discarded identity pairs cannot alter the expected recurrence. Preserve
F32/i32/Bool state, old-state reads, deferred simultaneous commits, conversions,
same-frame event order, negative-zero transport and all original partitions.

Execute all admitted short variants at 8,000/48,000/192,000 Hz and complete
caller MXCSR words `1f80 9fc0 3f80 5f80 7f80 9fe5`. Ordinary modules use separate
and exact in-place explicit splitting. Event modules additionally use direct
separate/in-place event calls. Compare every output/state/parameter row after
each nonempty callback and complete storage after each zero callback. Reset
restores initial persistent words while preserving final parameter bits.

## Independent raw-word public Program

The payload is a directly constructed valid Program, rather than source syntax.
No `.aud` representation or support for spelling NaN payloads is claimed. Retain
its exact specification JSON, Program dump, Plan and semantic descriptor.

Its first fifteen F32 Constant words are:

```
00000000 80000000 00000001 80000001 007fffff 807fffff
00800000 80800000 3f800000 33800000 3f000000
7fc01234 7fc05678 7f801234 ffc01234
```

Append the same complete list in reverse order and commit all thirty occurrences
directly to separate persistent F32 words. Signed zeros, subnormal sign/extent,
distinct quiet NaN payloads, signaling bits and NaN sign are separate exact keys.
No arithmetic uses a NaN transport word.

Append five finite arithmetic values using original/duplicate occurrences:
`1 + 2^-24`, `min_normal * 0.5`, `-min_normal * 0.5`,
`min_subnormal * 1`, `-min_subnormal * 1`. Commit their independently expected
nearest-even FTZ/DAZ words:

```
3f800000 00000000 80000000 00000000 80000000
```

The half-ULP tie rounds to the even significand of one. Normal underflow flushes
to signed zero; DAZ turns each subnormal operand into its signed zero.

The final node reads one parameter. Commit it to the thirty-sixth state word and
use it directly as output. The eight-frame exact parameter/output words are:

```
80000000 00000001 80000001 7fc01234
7fc05678 7f801234 ffc01234 00000000
```

The event list is independently fixed in `payload-spec.json`: frames 0 and 3
each have an earlier overwritten event followed by the declared output word;
every other frame sets its declared word once. The first parameter is initially
negative zero; all 36 states initially contain positive zero. The Program has
exactly 36 nodes, 36 F32 states, one parameter and a 38-word physical context.
At every frame, expect all thirty literal words, the five arithmetic words, and
the current parameter word in state. The entire output and parameter trace is
the declared eight-word table, including NaN payload bits without arithmetic.

Require all four ordinary/event O0/O3 images and all public routes under six
caller modes and the original eight-frame partitions, including zero calls.
48 kHz is sufficient for this rate-independent witness. Compare exact bit words;
do not replace NaN expectations with classification or float equality. Finite
arithmetic may set status flags, but the complete caller word must be restored.

## Exact public IR conservation

Retain ordinary/event Legacy and Interned SSA IR for all three cases: six full
pairs. Independently scan Plan Constant words to reconstruct first occurrence
representatives without querying the production interning table. Legacy setup
must contain every original occurrence; Interned setup must contain exactly the
first representatives in original order. Remove precisely each duplicate's
bitcast/opaque-load pair from Legacy setup. In the remaining loop, output and
commits, remap only Constant `%vN` operands to the independently found first
representative. Require the complete resulting body to equal Interned body.

Declarations and complete public wrappers must already be byte-identical across
literal policies, including context lengths, both MXCSR offsets, all lifecycle
stores/attributes, pointer/event guards, query words and status behavior. No
additional offset, instruction, attribute or wrapper normalization is allowed.
Both policies use the same public state bytes, fingerprint, parameter offset and
semantic descriptor; no scratch-based tick appears. Re-emission under every
caller mode must produce identical IR and preserve the complete mode word.

## Poly mechanism diagnostic and differential

Use the exact C013 eight-voice source, with pinned 2,049 values, 64 states,
37 parameters, 361 F32 literal occurrences and four distinct raw words. Require
both Interned O3 public modules to pass unchanged actual helper/import/frame
gates and load. Try both O0 forms; retain any actual-helper rejection without
linking/loading a DLL or relaxing the exclusive 4,096-byte bound.

Every successful variant runs the same sixteen-frame C013 parameter timeline
at three rates, six caller modes, four partitions and all public routes. Record
the full output/state/parameter reference traces. Poly expectations are a Plan
evaluator differential, explicitly not an independent numerical oracle. Retain
all matrix outcomes, objects, commands, disassembly, IR and successful DLLs.
Actual machine/unwind admission is a separate required gate; a reduced literal
count or static frame does not establish runtime speed.

## Actual CLI and unsupported scope

Require an actual short O3 event CLI build to match API DLL, IR, descriptor and
metadata bytes, then execute the independent table. Retain exact command, exit
code and stdout/stderr. Emitters reject Interned with Legacy/Compact layouts.
API requests reject unsupported backend/storage pairs before output creation.
CLI requests reject public Legacy/Compact, Native/NativeAllocated, internal SSA,
public check/inspect/render, invalid literal policy, invalid optimization and
missing policy value without creating requested output directories. Existing
internal LLVM interning remains supported through its own unchanged path.

These tests do not establish DAW, subjective listening, hardware timing,
concurrent callbacks or non-Windows behavior.
