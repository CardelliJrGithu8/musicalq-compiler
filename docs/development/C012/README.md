# C012: compiler-owned public event exports

The opt-in event pair lets the pinned MusicalQLang host use direct timed parameter processing and its single-slice in-place API. Native and LLVM O0/O3 emit the pair from the compiler's own Plan; default public builds retain the six-export C011 contract.

```powershell
. ./scripts/env.ps1
cargo build --release --offline --locked --bin audioc
./target/release/audioc.exe build ./examples/cooperation_effect.aud --abi public --public-events on --backend native --out ./artifacts/my-public-events
```

Use `--backend llvm --llvm-opt 0|3` for the two LLVM variants. The library entry point is `public::build_with_events`. Ordinary `public::build` and builds without `--public-events on` emit the original six exports. The event module adds `aud_query_events` and `aud_process_events`, advertising 4096 events of size 12 and alignment 4. Ordered coincident changes apply before their sample.

Raw calls validate the complete event list before changing parameters, state, output or MXCSR. Status precedence is prepared header 1, frames 2, events 4, buffers 3. Host wrappers may perform their own slice checks first. Nonempty event storage must be disjoint from state and output; overlap with read-only input is allowed. Lists must remain immutable during processing. Caller backing memory must be accessible; address arithmetic checks do not establish mapping.

Both processing functions have bounded fixed stack/unwind admission. Unsupported allocated public builds, delays, over-bound frames and event requests outside public build fail explicitly. No helper calls, runtime imports or backend fallback are accepted.

The first frozen campaign passes 84 release tests, 743 inherited complete-byte comparisons, thirteen event images and four event encoding comparisons. Both processing functions in every event image pass raw instruction/unwind inspection. Independent post-execution review accepts the selected scope with no material blocker. See [results](RESULTS.md), the frozen [experiment](EXPERIMENT.md), [declaration](declaration.json) and [source and evidence review](INDEPENDENT_REVIEW.md). The fresh [source](held-out.aud) and [manual rational oracle](held-out.json) were independently frozen before execution.

This slice makes no timing, callback-deadline, concurrent-mutation, DAW/KEEL, listening, exhaustive language parity or cross-platform claim.
