# C015 bounded acceptance witnesses (declared before execution)

No C015 compiler, evaluator, assembler, test or generated DLL was executed to
write this protocol or its expectations. C015 changes the LLVM public physical
context to persistent state words plus two MXCSR words. Literal interning is
not combined with it. The existing exclusive 4,096-byte actual-frame and
no-helper/no-import gates remain required.

## Independent typed short recurrence

Reuse the exact C014 `held-out.aud`, SHA-256
`ec49e98c1722560e387143230fc39cfa3bfe6236a0716c799e0fddaaa43c9189`.
The source is a declared reduction of C013 `held-out.aud`, SHA-256
`cd5c23f336d96ed1757474c00fbea23dffc7ea443ac803f342e6328d69ab8dd1`:
keep the prefix through `restored7`, omit `half8` through `restored299`, and
change only the retained commit from `held <- restored299` to
`held <- restored7`. Require byte-exact source equality with that transformation
before building. No newly generated oracle is substituted.

The independent C013 manifest, SHA-256
`4d44ba4a1ac5adb11c1aba3c1ccf067d26e2f96902935f7be904084495bd5ac0`,
and existing `tests/fixtures/public_compact_held_out_data.rs` remain the exact
expected eight output/state/parameter rows. All nonzero input dyadics have
binary32 exponent fields 125 through 127. Multiplying by one half and then two
shifts that exponent down and back without rounding, underflow or overflow;
negative zero remains negative zero. Removing 292 identity pairs preserves
every transition. The witness retains F32/i32/Bool state, old-state reads,
simultaneous deferred commits, conversions, coincident ordered parameter
events and negative-zero state/parameter transport.

Require LLVM O0 and O3 ordinary six-export and direct-event eight-export
modules for this short witness. Execute the actual pinned public host at
8,000/48,000/192,000 Hz, each of the original four partitions (including zero
callbacks), and the complete caller MXCSR words
`1f80 9fc0 3f80 5f80 7f80 9fe5`. Ordinary modules exercise explicit splitting
with separate and exact in-place buffers. Event modules additionally exercise
direct separate/in-place event APIs. Compare every retained output, persistent
state, parameter word and public header after each nonempty callback; zero
callbacks preserve complete instance storage. Every route restores the entire
caller word, including rounding/control and initial exception flags.

## Structural and public-boundary conservation

For the short witness, exact C013 Poly source, cooperation effect and an N=0
constant-quarter transport processor without inputs or parameters, reconstruct
the expected public body from the legacy internal LLVM block without consulting
any new physical-context mapping. Permit only the public internal symbol,
existing `alwaysinline` attribute, and saved/current MXCSR byte offsets `4*N`
and `4*N+4`. Require complete identical body text after those substitutions:
literal occurrences, source operation order, typed commits, constrained FP and
mode restoration remain fixed. No `mq_tick_v1` definition/reference is allowed.
Every literal physical context access lies within the `N+2` words.

Require one `[N+2 x i32]` context alloca in the ordinary wrapper, two in the
event module. For sources admitted by legacy layout, require identical whole
public IR after those two FP offsets and alloca extents change, plus exactly
`"no-builtin-memset"` on the named prepare/reset definition headers following
the retained attempt-02 repair. Each exact header occurs once; there are exactly
two such attributes. No IR instruction or other header may differ. This binds
query, preparation, lifecycle, pointer/buffer guards, event preflight/order and
status behavior independently of source-language lowering. Public state bytes,
fingerprint and parameter offset must match the existing compact public layout;
the exact semantic descriptor is separately compared after emission.

Malformed state bytes, parameter offset, fingerprint extent, frame declaration
and a contradictory compact certificate must reject in both LLVM emitters.
Mismatched Program/Plan meaning must reject at layout construction. Both native
encoders reject SSA layouts. SSA API requests for Native/NativeAllocated and a
valid 1,024-persistent-word Program reject before creating any output directory.
Compaction cannot remove actual persistent state or relax the stack bound.

Use the four short modules for raw query canaries, zero callbacks, capacity,
state/buffer overlap, partial input/output overlap, invalid parameter index,
late-invalid/unsorted event atomicity, status precedence, reset preserving
parameters, release poisoning only the magic word, rejected released calls, and
successful reprepare. Guard/lifecycle calls restore every declared caller mode.
These additions cover the changed context path; the broader unchanged public
ABI tests remain regression gates.

## Poly admission diagnostic and reference differential

Reuse the exact frozen C013 `poly.aud`. Its pinned Plan has 2,049 scalar values,
64 persistent states and 37 parameters. The legacy context is 2,115 words;
the SSA context is exactly 66 words. Require both ordinary and event O3 modules
to pass all actual helper/import/frame gates and load. Each O0 form is a
predeclared diagnostic: either it succeeds and is fully exercised, or rejects
only for the existing actual helper/stack-probe instruction gate before DLL
link/load. No fallback, stack probe implementation, policy relaxation, pressure
tuning or numerical change is permitted after seeing an outcome.

Each successful Poly variant runs the existing C013 sixteen-frame parameter
timeline at all three rates, six caller modes, four partitions and all public
routes. Retain complete reference output/state/parameter timelines. These Poly
expectations are explicitly a Plan evaluator differential, not an independent
numerical oracle. The actual no-input module also ignores a deliberately
misaligned input pointer into allocated instance state. Retain every
success/rejection in JSON together with emitted source, Program, Plan,
commands, objects, raw/optimized IR, disassembly and successful DLLs. Actual
unwind/frame/helper inspection remains separate from numerical correctness.

## Actual CLI witnesses and scope

An actual O3 event CLI build of the short source with `--abi public --backend
llvm --public-storage ssa --public-events on` must match the API's full DLL,
IR, descriptor and metadata bytes, then pass the independent timeline. Save
exact command, exit code, stdout/stderr and source/oracle provenance.

Reject without output creation: internal ABI; check/inspect/render commands;
Native/NativeAllocated; invalid storage; invalid optimization; missing storage
value; and public SSA combined with `--llvm-literals interned`. That last policy
continues to apply only to internal LLVM build/render. Preserve default output
bytes through the full inherited regression comparison. Neither smaller IR
context nor an admitted generated frame demonstrates runtime speed or DAW,
hardware, native listening, non-Windows or concurrent-callback validation.
