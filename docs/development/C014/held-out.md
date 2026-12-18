# C014 bounded test witnesses (declared before execution)

The independent numerical expectations below are fixed before any C014 compiler,
evaluator, generated DLL, or timing run. This file does not claim execution.

## Reused typed recurrence

The source is derived from C013 `held-out.aud` (SHA-256
`cd5c23f336d96ed1757474c00fbea23dffc7ea443ac803f342e6328d69ab8dd1`).
Keep its prefix through `restored7`, remove exactly `half8` through
`restored299`, and retain all five deferred commits, replacing only
`held <- restored299` with `held <- restored7`. Save that actual shortened
source with the C014 artifacts and bind its own hash separately.
The frozen shortened source is C014 `held-out.aud`, SHA-256
`ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189`.
Before building, the test requires exact text equality with the declared
transformation of the frozen original.

The C013 independent manifest (SHA-256
`4d44ba4a1ac5adb11c1aba3c1ccf067d26e2f96902935f7be904084495bd5ac0`)
and its existing Rust transcription remain the expected output/state/parameter
words. No new oracle is obtained from the compiler or evaluator. On every frozen
input, multiplying by one half and then two is an exact identity: the finite
nonzero dyadics remain normal, and negative zero stays negative zero. Removing
292 identity pairs therefore preserves every expected transition, including
same-frame event order, simultaneous commits, Bool/i32 state and negative-zero
transport. This reduction targets O0/O3 correctness without confusing a large
literal-pressure probe with an independent oracle.

Require legacy and interned O0/O3 images for this reduced witness. Execute both
tick/block routes, separate/in-place buffers, six caller MXCSR words, three
sample rates and the four original partitions. Parameter events use the existing
internal host's explicit segment splitter; there is no generated event export.

## Independent bit-pattern Plan

In source order, construct F32 constants with these 15 distinct words:

```
00000000 80000000 00000001 80000001 007fffff 807fffff
00800000 80800000 3f800000 33800000 3f000000
7fc01234 7fc05678 7f801234 ffc01234
```

Repeat the complete list in reverse order. Commit every occurrence directly to
its own F32 persistent word. Transport must preserve exactly these 30 words:
signed zeros, positive/negative min/max subnormals, distinct quiet NaN payloads,
signaling NaN bits and NaN sign are distinct interning keys. No floating-point
operation is applied to the NaN transport witnesses.

Append five arithmetic values, using duplicate occurrences across operands:
`1 + 2^-24`, `min_normal * 0.5`, `-min_normal * 0.5`,
`min_subnormal * 1`, and `-min_subnormal * 1`. Commit those five values after all
literal words. The exact expected words under the established nearest-even
FTZ/DAZ policy are respectively:

```
3f800000 00000000 80000000 00000000 80000000
```

The output is the first arithmetic value, exactly `3f800000`. The half-ULP tie
rounds to the even significand of one; normal underflow flushes to signed zero;
DAZ maps each subnormal operand to its signed zero before multiplication. Require
all four legacy/interned O0/O3 images. All routes must restore the complete six
caller MXCSR words even when arithmetic sets exception status flags.

The IR proof derives first representatives only by scanning Plan constant words,
independently of the emitter mapping. Require exact first-occurrence order of
opaque setup literals, exact tick text, and identical loop text after only
replacing constant SSA operands with their independent representatives. This is
a structural conservation check paired with independent execution expectations.

## Poly admission diagnostic and differential

Reuse the exact C013 `poly.aud` with the pinned eight-voice Plan. Try legacy and
interned O0/O3 under the unchanged no-helper artifact gate. Interned O3 is required
to succeed. Other variants are diagnostic: they may succeed, or reject only for
the existing unsupported-call gate, with the emitted evidence retained and no
DLL loaded. This policy is fixed before running and does not permit fallback.

Every successful variant runs the same C013 parameter timeline across the six
caller modes, tick/block and separate/in-place routes, three rates and four
partitions. The expected Poly trace is explicitly a Plan reference differential,
not an independent numerical oracle. Record both success/rejection and the full
reference trace. Source-order operation and generated-frame evidence are separate
gates; neither static literal counts nor admission demonstrates speed.

## Actual CLI witnesses

Require an actual interned O3 reduced-witness CLI build to match API DLL, emitted
IR and exact descriptor bytes, then load it against the frozen table. Also run
actual block and tick CLI renders of a short constant-quarter state witness:
`y = memory + 0.5 - 0.5`, with `memory = 0.25` committed unchanged. At 48 kHz and
0.001 seconds both WAV files must contain exactly 48 copies of `3e800000`.
Unsupported backend/ABI/command, invalid policy, invalid optimization and missing
value forms must reject without creating their requested output directories.
