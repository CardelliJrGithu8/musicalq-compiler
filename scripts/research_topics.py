TOPICS = []


def add(number, slug, title, group, priority, decision, questions, experiment, reject, sources):
    assert len(questions) == 6
    TOPICS.append(dict(number=number, id=f"C{number:02d}", slug=slug, title=title,
                       group=group, priority=priority, decision=decision,
                       questions=questions, experiment=experiment,
                       reject=reject, sources=sources))


add(1, "observable-audio-semantics", "Observable audio semantics and optimization legality",
    "A Semantics and verification", "First",
    "Define the smallest observable contract that lets an audio compiler optimize aggressively while preserving the user's program.",
    [
        "Which output samples, persistent states, channel identities, event order, latency and random streams must remain observable? Distinguish private implementation state from state that becomes audible after later automation or reactivation.",
        "Formalize one tick with prior-state reads and simultaneous next-state commits. Give a synthetic two-state recurrence where sequential assignment changes sound, even when its first output looks correct.",
        "Under what conditions may blocks be split, merged or reordered? Derive a fragmentation invariant for timestamped parameter events and identify explicitly block-dependent constructs that break it.",
        "Define strict equivalence on a pinned floating-point target, including signed zero, exceptional values and denormals. Contrast bit equality, an allowed representational equivalence, and a separately declared approximation.",
        "What minimal rate, effect, alias and state-identity information must survive lowering to decide DCE, hoisting and fusion? Give a concrete illegal rewrite and the missing proof obligation.",
        "Propose an executable semantic contract suite that an independent language team and compiler team can both implement. Which observations reveal a shared mistake that two agreeing backends would otherwise miss?",
    ],
    "Specify a two-state rotation, an accumulator and a parameter jump at absolute frame 17. Compare one 63-frame call with partitions 1/7/17/38, then reactivate a muted route and compare future state and output. Include a deliberately sequentialized state commit as a failing control.",
    "Reject a contract that permits freezing future-audible state, silently moves an event, or cannot classify the deliberately wrong commit implementation.",
    ["langref", "faust", "alive2"])

add(2, "shared-audio-ir", "A shared audio IR for LLVM and original native code",
    "A Semantics and verification", "First",
    "Choose a compact shared representation that preserves audio structure long enough to optimize it and gives both backends identical inputs.",
    [
        "Compare a typed audio DAG, SSA with basic-block parameters, region-based loops and a small machine-oriented IR. Which minimum layers are justified for scalar ticks, event segments and voice batches?",
        "Design explicit state snapshots, commits, rates, memory effects, channels, voice identity and read-only table operations. Which fields are semantic obligations and which are optional analysis results?",
        "Define verifier rules for dominance, loop-carried values, causal feedback, bounds, types and the floating-point environment window. Show malformed IR cases that ordinary type checking misses.",
        "Where should planning end and code generation begin so a fixed-plan comparison is fair? Assign loop shape, state layout, specialization, scheduling and spill choices to concrete boundaries.",
        "How can a stable versioned frontend contract evolve without either team silently changing old programs? Specify capability negotiation, unsupported diagnostics and migration tests.",
        "Propose one technically motivated alternative to lowering everything immediately to LLVM IR. Compare its implementation cost, debugging value and retained optimization opportunities without requiring a wholesale MLIR adoption.",
    ],
    "Give a complete small shared-IR sketch for gain plus a user-defined one-pole recurrence, including source spans and deferred commits. Feed the exact serialized plan to two backends and compare state after uneven block partitions.",
    "Reject a representation that hides state ordering, embeds LLVM-only semantics in the supposedly shared contract, or needs a new intrinsic for every user-written sound.",
    ["langref", "codegen", "faust"])

add(3, "floating-point-environment", "Floating point policy and correct audio code generation",
    "A Semantics and verification", "First",
    "Define precise strict and opt-in approximate numerical policies that survive folding, optimization, native emission and host entry or exit.",
    [
        "Compare gradual underflow with explicit FTZ/DAZ for an audio language. Explain operand flushing, result flushing, signed-zero behavior, host mode preservation and the limits of reproducing these semantics with software arithmetic.",
        "Under a chosen environment, which folds and identities are legal? Analyze subnormal multiplied by one, addition of signed zero, cancellation, overflow and NaNs; separate real-number algebra from binary32 evaluation.",
        "Compare ordinary LLVM floating-point operations, strictfp, constrained intrinsics and per-operation fast-math flags. How can register-only arithmetic move across an MXCSR change despite memory clobbers?",
        "Design save, switch and restore rules for rounding, exception masks and sticky flags. Which Microsoft ABI rules and abnormal-exit behavior must the host and generated function explicitly acknowledge?",
        "Which properties can be bitwise reproducible on pinned Windows x64, and which require weaker stated equivalence? Do not assume scalar and vector min/max have the intended NaN or zero tie semantics.",
        "Develop an independent adversarial matrix for frontend folding, LLVM O0/O3 and custom native execution. Which sampled tests need exhaustive bit-pattern checks or proof to support a stronger claim?",
    ],
    "Use synthetic identity, multiply-add-without-contraction, division and feedback cases with signed zeros, smallest and largest subnormals, infinities, quiet NaNs and rounding-boundary values. Vary caller MXCSR modes and compare output, state and restored mode.",
    "Reject any candidate that wins by changing the numerical allowance, uses blanket fast math in strict mode, or only tests ordinary finite amplitudes.",
    ["langref", "x64"])

add(4, "independent-oracles-and-fuzzing", "Independent semantic oracles and compiler fuzzing",
    "A Semantics and verification", "First",
    "Design a correctness laboratory that can expose shared frontend, planner and backend errors rather than merely confirming agreement.",
    [
        "What independence is needed among a source evaluator, typed-IR evaluator, lowered-IR evaluator and native harness? Identify common-mode bugs if all use the same folding or state-commit helpers.",
        "Design a grammar-aware generator for functions, state recurrences, parameters, exceptional floats, child processors and bounded delay operations. How should it balance valid programs with precise negative diagnostics?",
        "Which metamorphic relations are valid under strict floating point? Analyze block fragmentation, reset, instance isolation, dead pure code and parameter schedules; explicitly reject algebraic identities that are not legal.",
        "How should a reducer preserve statefulness, event timing, numeric triggers and the failing backend path while shrinking a counterexample?",
        "Separate deterministic seed replay, coverage guidance, property tests and long adversarial campaigns. What corpus and artifact metadata are necessary to reproduce a failure after a compiler update?",
        "How do you verify that the test harness itself is sensitive? Introduce controlled faults in state order, event offsets, an instruction encoding and a spill slot, without letting them into production.",
    ],
    "Outline a default corpus of 200 small synthetic programs and a bounded extended campaign. Require analytical checks for three hand-derived recurrences and fault injection that demonstrably fails before trusting randomized backend agreement.",
    "Reject an oracle that calls the optimizer's own fold routines for its expected result, a campaign with unreplayable failures, or a harness that cannot detect seeded mistakes.",
    ["alive2", "langref", "codegen"])

add(5, "translation-validation-and-proofs", "Translation validation for floating point and stateful transforms",
    "A Semantics and verification", "First",
    "Identify the strongest affordable verification method for each compiler transformation without claiming proof of an entire arbitrary DSP program.",
    [
        "Compare translation validation, verified rewrite rules, SMT bitvectors, SMT floating point, bounded model checking and exhaustive small-domain execution. Which covers a strict scalar arithmetic subset accurately?",
        "What do Alive2 and related primary research actually support for floating point, memory, loops and target-specific environment operations in relevant versions? State unsupported semantics rather than inferring coverage.",
        "How can prior-state reads and simultaneous commits be modeled without erasing time? Specify what one-step equivalence plus an invariant does and does not prove about long recurrences.",
        "Define proof obligations for DCE, invariant hoisting, state-layout remapping and voice-lane permutation. Include event times, aliases and externally observable order where relevant.",
        "How should timeouts, unknown solver results, unsupported instructions and failed invariants affect code generation? Give a safe fallback or rejection policy with bounded verification cost.",
        "Propose a hybrid validation pipeline combining proofs for a restricted subset with differential and adversarial tests for the rest. What should an optimization remark truthfully say about each evidence level?",
    ],
    "Reduce four candidate rewrites to small formulas or transition relations: pure dead-node removal, hoisting a stable parameter, simultaneous-state remapping and an invalid reassociation. Request tool commands or precise pseudocode and expected proof or counterexample outcomes.",
    "Reject any proposal that treats solver timeout as success, proves real-number algebra while emitting binary32 code, or turns a finite loop unroll into a universal equivalence claim.",
    ["alive2", "langref", "egg"])

add(6, "bounded-compilation-and-hostile-inputs", "Bounded compilation and hostile input handling",
    "A Semantics and verification", "First",
    "Keep source analysis, graph expansion, optimization and executable loading within explicit resource limits while allowing useful user-defined DSP.",
    [
        "Where do deeply nested expressions, recursion diagnostics, processor expansion, huge constants, delay capacities and repeated specialization cause superlinear work or stack exhaustion?",
        "Design separately enforced bounds for parsing, typed IR, optimization search, code size, persistent state, scratch and compile jobs. Which must be checked before allocating or expanding?",
        "How should cancellation and deterministic failure work across worker threads and native tool subprocesses? Avoid unbounded retries and partial artifact publication.",
        "What checks should reject malformed serialized IR, object metadata, state blobs and cache entries? Distinguish format validation from a sandbox for the behavior of arbitrary native code.",
        "How can Rust panic/unwind paths, integer size overflow, stack usage and external tool failure be tested without claiming Rust alone makes emitted machine code safe?",
        "Propose a scalable alternative to one global hard limit, such as explicitly declared compilation budgets or staged expansion. Explain complexity guarantees and which useful programs it would reject.",
    ],
    "Construct synthetic inputs around each declared limit, including a wide composition graph, a deep expression and an optimizer search explosion. Measure elapsed compilation time and peak memory with cancellation and truncated-cache failures.",
    "Reject a scheme that allocates the forbidden object before checking its size, cannot terminate a cancelled job, or mistakes trusted native modules for safely sandboxed third-party programs.",
    ["langref", "codegen", "orc"])

add(7, "windows-x64-abi", "Windows x64 ABI and audio kernel boundaries",
    "B Native code and fair baselines", "First",
    "Make custom-emitted audio kernels correct Microsoft x64 functions before evaluating their speed.",
    [
        "Derive argument placement for mixed pointer, integer and f32 signatures, including position-dependent XMM arguments and parameters beyond four. Contrast this with System V only to prevent accidental substitution.",
        "Which GPRs, vector registers and control-state fields are preserved? Explain XMM preservation with AVX widths, stack alignment, shadow space and the absence of a Windows red zone.",
        "When are leaf functions genuinely exempt from unwind records, and when do stack adjustment or preserved-register use require pdata/xdata? Include stack probing and a finite frame budget.",
        "Compare a scalar tick ABI, a bounded block ABI and a prepared module ABI. Quantify the sources of per-tick call overhead and identify which boundary is fair for production comparison.",
        "Specify ownership, alignment, allowed buffer aliasing, zero-length calls, frame/event bounds and deterministic errors. Which raw-pointer properties cannot be validated by a native ABI?",
        "Design an independent ABI harness with register sentinels, stack canaries, malformed arguments, mode preservation and unwind inspection. What additional Windows execution is needed after object emission?",
    ],
    "Provide three synthetic signatures and a tiny caller/callee test plan that verifies argument locations, preserved registers and state across repeated calls. Compare a stack-free leaf with a spilling function with explicit unwind data.",
    "Reject any result based only on successful linking, copied System V conventions, an undeclared stack scratch area, or nonvolatile writes without preservation.",
    ["x64", "coff", "codegen"])

add(8, "original-encoder-and-coff", "An original x64 encoder and COFF emitter",
    "B Native code and fair baselines", "First",
    "Define the smallest original machine-code backend that compiles useful audio arithmetic and state without forwarding to LLVM.",
    [
        "Choose an initial SSE2 instruction subset for constants, loads, stores, arithmetic, comparisons, select, bounded loops and recurrences. Separate instruction selection from byte encoding and object emission.",
        "Explain the exact encoding obligations for prefixes, REX, ModRM, SIB, displacement widths, immediates and branches. Which boundary cases tend to pass normal arithmetic tests while producing wrong bytes?",
        "Design a minimal COFF writer with symbols, relocations, read-only constants and required unwind sections. What should remain the responsibility of a declared external linker?",
        "How can generated encodings be checked against a trusted assembler and disassembler without making assembled source the production backend? Address multiple valid encodings of the same instruction.",
        "Define native-only mode, coverage reporting and whole-module fallback metadata. How do you prove a conformance test actually executed custom code rather than a hidden LLVM artifact?",
        "Propose a staged implementation sequence that reaches a user-defined recurrence early, then grows safely. Which explicit restrictions reduce risk without disguising a prewritten DSP catalog as a compiler?",
    ],
    "Plan byte and execution tests at displacement and branch-range boundaries, across supported register combinations, and with read-only constant relocations. Retain raw encoded bytes, independently assembled comparison objects, disassembly and the executed module identity.",
    "Reject a backend whose only native work is renaming LLVM output, which silently falls back in native-only tests, or which declares original encoding without in-project encoding evidence.",
    ["codegen", "coff", "x64"])

add(9, "register-allocation-for-audio", "Register allocation for recurrent audio kernels",
    "B Native code and fair baselines", "Early",
    "Choose a register allocation strategy that improves short audio kernels without sacrificing state semantics or predictable compilation.",
    [
        "Compare linear scan, graph coloring and bounded local search for short SSA kernels. What workload properties make a simpler allocator competitive, and where does it fail?",
        "Derive liveness for state snapshots, deferred commits, loop-carried values and parameter invariants. Show how apparently harmless fusion lengthens ranges and creates spill pressure.",
        "Specify register classes, fixed operands, two-address constraints, caller/callee-saved choices and spill/reload legality under Microsoft x64.",
        "Compare preallocated context spills with stack spills and rematerialization. Which constants may be rematerialized safely under the floating-point policy, and which environment-sensitive values must not be folded?",
        "How should alias information and state layout affect spill placement and reload elimination? Include a case where an intervening store invalidates a cached load.",
        "Propose one original bounded scheduling/allocation candidate, compare it with established allocation, and define a disconfirming kernel family. Include compile time, frame size and code-size costs.",
    ],
    "Use a chain recurrence, two parallel filters and a fused waveshaper with 4/8/16/32 live temporaries. Compare useful instruction count, spills, maximum frame bytes and measured kernel cost against an all-scratch baseline and competent LLVM.",
    "Reject a win caused by omitted state commits, unmatched register assumptions, weaker numerics, or favorable cases selected after observing the results.",
    ["codegen", "x64", "mca"])

add(10, "dependency-aware-machine-scheduling", "Dependency aware instruction scheduling",
    "B Native code and fair baselines", "Early",
    "Find scheduling opportunities in independent audio work without violating recurrences or relying solely on throughput models.",
    [
        "Build dependency graphs for arithmetic, state memory, aliasing and floating-point environment operations. Which instructions may legally move, and which must stay ordered?",
        "Distinguish dependency latency, reciprocal throughput, execution-port pressure, front-end bandwidth and load/store bottlenecks. What observations separate them on actual hardware?",
        "Compare list scheduling, software pipelining and interleaving independent voices or channels. Explain why adjacent samples of a recurrence are not interchangeable independent work.",
        "How should a scheduler trade instruction overlap against increased live ranges, spills and code size? Give an example where the latency-oriented schedule is slower overall.",
        "Design a bounded search over schedules for short kernels. Define the legal search space, deterministic replay, cutoff and fallback; do not call a locally best schedule globally optimal.",
        "How should llvm-mca, instruction documentation and hardware experiments be combined? Identify model omissions and cross-microarchitecture failures that could overturn an apparent prediction.",
    ],
    "Compare four independent recurrences with one long dependent recurrence and a memory-heavy table kernel. Hold instruction semantics fixed, retain schedules and spill counts, and test a predicted win plus a predicted losing case.",
    "Reject a claim based only on static analyzer cycles, a reordered feedback path, or a schedule whose gain disappears when spill and frontend costs are included.",
    ["mca", "codegen", "benchmark"])

add(11, "competent-llvm-audio-lowering", "Competent LLVM lowering for strict audio workloads",
    "B Native code and fair baselines", "First",
    "Establish a strong LLVM path and identify genuine missed opportunities before investing in competing custom code generation.",
    [
        "Which typed IR shapes expose voice independence, rate invariance, loop bounds and state dependencies effectively to LLVM? Compare scalar SSA, explicit vector IR and ordinary loops.",
        "How do constrained floating-point operations, aliases, opaque constants and environment changes interact with loop and SLP vectorization? Distinguish necessary correctness barriers from avoidable obstacles.",
        "Define a version-pinned pass pipeline, target triple, data layout, CPU features and numerical permissions. What metadata can be justified, and which noalias, inbounds or range assertions would be invented?",
        "Use optimization remarks, before/after IR and disassembly to diagnose a reduced missed optimization. When should the fix be better frontend/planner IR rather than an LLVM fork?",
        "Compare normal optimization with targeted audio passes and disabling one pass at a time. Explain how to avoid an intentionally weak scalar LLVM baseline.",
        "Propose the smallest custom LLVM-pass experiment for a demonstrated reduced case. Include maintenance burden, compatibility tests and the result that should make the project abandon that pass.",
    ],
    "Outline matched gain, user-written recurrence and independent-voice kernels under LLVM O0/O3, default vectorizers and an explicit vector plan where lawful. Capture missed-vectorization reasons and verify the exact numerical contract before timing.",
    "Reject a custom-backend advantage obtained by disabling legitimate LLVM optimizations, supplying asymmetric alias knowledge, or comparing different execution plans as if only instruction selection changed.",
    ["langref", "vectorizers", "remarks", "codegen"])

add(12, "fair-backend-competition", "Fair competition among native code backends",
    "B Native code and fair baselines", "First",
    "Design comparisons that identify where custom native generation wins, ties or loses against optimized LLVM and an equivalent compiled baseline.",
    [
        "Define fixed-plan comparisons separately from end-to-end compiler comparisons. Which loop shapes, layouts, helper implementations, target features and specialization inputs must be identical in the first?",
        "Construct a competent C++ baseline and LLVM baseline with comparable tuning opportunity, semantics and observable outputs. Which compiler/version combinations matter for Windows production deployment?",
        "Design stateless, recurrent and polyphonic workload families with development and held-out cases. Include low voice counts, odd frames, active automation and a source-defined algorithm absent from builtins.",
        "Specify counterbalanced variant order, warmup, repetitions, anti-dead-code-elimination checks, timer overhead and process-local controls. Distinguish stable measurements from systematically biased ones.",
        "How should correctness gates, practical effect thresholds, uncertainty, regressions, code size and compilation/setup cost govern promotion? Set criteria before looking at candidate timings.",
        "What provenance proves the executed backend, artifact and input identity? Design a deliberately faulty competitor that the harness rejects before any timing headline is generated.",
    ],
    "Provide a machine-readable result schema and a pilot with blocks 32/64/127/256, voices 1/3/4/5/16, and 44.1/48/96 kHz on a reduced matrix. State why no universal speedup or DAW CPU-meter prediction follows.",
    "Reject a comparison with a correctness failure, unmatched numerical or quality allowance, hidden fallback, inadequate tail samples, or omitted setup work when reporting end-to-end benefit.",
    ["benchmark", "vectorizers", "mca"])

add(13, "event-aware-invariant-computation", "Event aware invariant computation and rate planning",
    "C Audio optimization", "Early",
    "Move expensive invariant work out of sample loops without moving automation or turning audio-rate modulation into slower control updates.",
    [
        "Define an availability lattice for initialization, preparation, event, block and sample computations. How do dependencies, effects and mutable parameters determine the lawful placement of an expression?",
        "Derive exact processing segments from sample-offset events, including equal-offset ordering, offset zero, events at a block boundary and malformed or overflowing queues.",
        "Compare segment-level hoisting, change-driven recomputation and dependency caches. What invalidation keys are required for sample rate, transport, table identity, structural state and parameter changes?",
        "Show counterexamples involving smoothing, coefficient interpolation, nonlinear modulation and feedback. When does slowing an update change the algorithm rather than optimize an invariant?",
        "How should redundant event values and stable parameter regions be handled without changing event observability or doing unbounded work in a callback?",
        "Propose a different execution plan that jointly groups invariant regions and sample kernels. Estimate break-even work and explain how rapid automation or tiny blocks may defeat it.",
    ],
    "Use a source-written coefficient calculation feeding a recurrence, with stable parameters, jumps at frames 0/17/31 and dense per-sample modulation. Compare exact event segmentation with a per-sample baseline and check future state after every split.",
    "Reject a gain that samples an automatable parameter only once per block, ignores cache invalidation, or changes smoothing or event order.",
    ["faust", "langref", "benchmark"])

add(14, "fusion-and-scratch-lifetimes", "Kernel fusion and scratch storage lifetimes",
    "C Audio optimization", "Early",
    "Reduce redundant work and intermediate buffers while controlling register pressure and preserving state and aliasing semantics.",
    [
        "Which pure graph nodes can be shared, duplicated, eliminated or fused? Specify effect, alias, floating-point and state-read preconditions for each transformation.",
        "Compare scalar value fusion, block buffer fusion and tiled fusion. Which intermediates must survive event segments or block boundaries, and which may reuse storage?",
        "Develop a lifetime analysis for scratch buffers and next-state snapshots. Include fan-out, shared effects, in-place buffers and overlapping lifetimes that a simple topological allocator misses.",
        "Why can maximal fusion worsen performance through spills, instruction-cache growth or lost vectorization? Derive a small example with two competing legal fusion boundaries.",
        "How should fusion interact with invariant hoisting, voice batching and read-only table access? Design ablations that distinguish individual effects from interactions.",
        "Propose a joint fusion and allocation heuristic using measured costs rather than node count alone. Compare it with an established greedy method on held-out graphs.",
    ],
    "Use synthetic chains, diamonds and a voice-to-shared-effect graph. Compare unfused, maximally fused and cost-selected plans, retaining temporary bytes, peak live values, spills, code size and matched native timing.",
    "Reject a candidate that overwrites a still-live buffer, uses an unjustified noalias promise, or reports fewer stores while hiding a larger spill or code-cache cost.",
    ["codegen", "langref", "mca"])

add(15, "simd-across-independent-voices", "SIMD across independent voices",
    "C Audio optimization", "Early",
    "Compile independent voices into useful SIMD work while preserving each voice's recurrence, identity and contribution to the mix.",
    [
        "Derive legality conditions for vectorizing across voices rather than time samples. Include shared/global feedback, voice-local state, random streams and cross-voice dependencies.",
        "Compare loop vectorization, explicit vector IR and vector-native instruction selection. Which scalar fallback and tail handling are necessary at counts below and around lane width?",
        "How should strict reduction order be preserved when combining voice outputs? Explain whether a vector tree sum is legal under the default numerical policy.",
        "Design data mappings for persistent voice state, scalar parameters, per-voice controls and tables. State the alignment and aliasing facts that must be established by preparation.",
        "Compare SSE2, AVX2 and wider vectors under occupancy, register pressure, code size and hardware support constraints. Do not infer a wider instruction set is always faster.",
        "Propose an alternative grouping strategy for heterogeneous voices. Define the overheads and the sparse or low-count workload that could make scalar processing win.",
    ],
    "Compile a source-defined recurrence plus nonlinear arithmetic for 0/1/3/4/5/7/8/9/16/33 voices. Test strict mixing, independent states and note identity before comparing useful lane occupancy and cost.",
    "Reject time-axis parallelism that ignores recurrence dependence, a changed sum order in strict mode, or a result measured only at full SIMD occupancy.",
    ["vectorizers", "faust", "codegen"])

add(16, "sparse-voices-and-masked-simd", "Sparse voices and masked SIMD execution",
    "C Audio optimization", "Early",
    "Choose bounded sparse-voice execution plans that preserve identity and state during note allocation, stealing and lane regrouping.",
    [
        "Compare fixed masked groups, compact active lists, stable lane assignments and regrouping by kernel shape. Which state movement and branch costs dominate each approach?",
        "Define active, releasing, muted and inactive states separately. When may a lane stop executing, and how is its phase, envelope and random stream preserved on reactivation?",
        "How should voice ID map to state after compaction or lane permutation? Give a migration rule that does not accidentally attach an old envelope to a new note.",
        "Analyze masked operations whose inactive lanes may still produce exceptions, invalid table indices or memory access. Which instruction semantics require scalarization or safe operands?",
        "Design deterministic lane tails and overload behavior when activity changes inside an event segment. Avoid allocation and unbounded rebuilding in the callback.",
        "Propose a occupancy-aware hybrid plan with bounded regrouping work. Compare it against fixed groups and define a churn pattern that should disconfirm the benefit.",
    ],
    "Use a synthetic 32-slot voice pool with one sustained voice, bursts of notes, rapid steals, long releases and alternating kernel shapes. Track voice IDs, future outputs, state migration bytes and observed callback tails.",
    "Reject any plan that silently freezes a release, migrates the wrong state, hides unsafe inactive-lane access, or excludes voice churn from the measurement.",
    ["vectorizers", "codegen", "portaudio"])

add(17, "audio-state-layout-and-cache", "Audio state layout and cache behavior",
    "C Audio optimization", "Early",
    "Choose state and table layouts that reduce real data movement without imposing one layout on every audio graph.",
    [
        "Compare AoS, SoA and tiled AoSoA for voice-local recurrences, sparse voices and shared effects. Derive byte traffic and stride for at least one concrete kernel.",
        "Which state fields should remain adjacent for scalar locality, and which should be contiguous for SIMD? Include parameter/state separation, read-only constants and scratch snapshots.",
        "Analyze cache working sets, alignment, false sharing, prefetch usefulness and table locality. Which characteristics can be modeled and which require hardware measurement?",
        "How do note churn, heterogeneous voices, multiple plugin instances and large wavetable sets alter a layout that wins on a tiny warmed kernel?",
        "Specify layout fingerprints, state-schema compatibility and migration ownership. How can the compiler change layout without making presets or live switching depend on raw storage bytes?",
        "Propose a bounded joint choice of tile size, voice grouping and fusion. Compare it with a fixed SoA baseline using unseen graph shapes.",
    ],
    "Provide concrete offset maps for a voice with four scalar states and two parameters under AoS/SoA/AoSoA. Test 1/5/16/64 voices and small versus cache-stressing synthetic tables, measuring traffic, footprint and cost.",
    "Reject a layout win that omits migration, assumes false alignment, benchmarks only warmed tiny state, or changes which state belongs to a voice.",
    ["codegen", "vectorizers", "benchmark"])

add(18, "static-patch-specialization", "Static patch specialization and code size",
    "C Audio optimization", "Early",
    "Remove genuinely fixed structural work ahead of time while retaining fast automation and controlling variant growth.",
    [
        "Which controls are structural, preparation-time constants or sample-accurate runtime parameters? Specify how the language and host declare these categories instead of inferring permanence from a current value.",
        "When can inactive routes, branches and processors be removed? Analyze hidden future state, reactivation, feedback and read-only table identity as specialization dependencies.",
        "Compare whole-patch, subgraph and kernel specialization. Quantify variant count, code size, instruction-cache pressure and redundant compilation.",
        "Derive a break-even model including compile/setup cost, state migration and expected patch lifetime. Explain why amortized savings do not excuse a callback deadline miss.",
        "Design cache keys, invalidation, opt-out and a correct generic fallback. Give both LLVM and custom native paths the same knowledge and permitted specialization.",
        "Propose a lifetime-aware specialization policy that differs from compiling every combination. State what prediction errors should cause the policy to defer rather than gamble.",
    ],
    "Use a synthetic graph with optional unison branches, two fixed table choices and an automatable gain. Compare generic, whole-patch and regional variants under stable patches and rapid structural changes.",
    "Reject a speedup that treats a changing parameter as constant, discards future-audible state, ignores variant memory, or excludes setup from an end-to-end claim.",
    ["langref", "orc", "benchmark"])

add(19, "feedback-and-causal-delay", "Feedback and causal delay lowering",
    "D DSP fidelity and numerical algorithms", "Early",
    "Make causal feedback explicit and optimize delay/state storage without silently changing update timing or introducing an algebraic-loop solver.",
    [
        "Specify supported delay semantics, initialization, reset, tap bounds and simultaneous read/write order. Distinguish one-sample state from a general delay line.",
        "How should the verifier detect unsupported zero-delay cycles while accepting causal cycles? Give a graph that is topologically cyclic but has a valid delayed schedule.",
        "Compare ring buffers, mirrored storage, power-of-two capacities and batched access. Which transformations preserve logical capacity and tap behavior, and which change it?",
        "Define integer and floating tap conversion, exceptional-value handling and fractional-delay policy. Do not replace rounding with truncation without a source-level contract.",
        "How can code motion, fusion and vector lanes interact with read-after-write hazards when delay capacity or tap distance is smaller than a processed chunk?",
        "Propose an alternative exact delay schedule or memory arrangement for a measured case. Include a losing small-delay or modulation-heavy workload and migration costs.",
    ],
    "Specify impulse, wraparound and feedback tests for capacities 1/3/8/127 with taps near boundaries and sample-offset tap changes. Compare output and ring state across odd block partitions and resets.",
    "Reject unsupported algebraic loops accepted optimistically, a changed tap rounding rule, or a chunked schedule that reads samples written too early.",
    ["faust", "langref", "codegen"])

add(20, "parallelizing-recurrences-in-time", "Parallelizing recurrences across time",
    "D DSP fidelity and numerical algorithms", "Research",
    "Determine when scan, look-ahead or transformed recursive filters are legitimate compiler optimizations and when they are separately allowed numerical experiments.",
    [
        "Derive parallel prefix or state-transition formulations for a first-order recurrence and a small linear state-space system. Identify the assumptions required for constant and time-varying coefficients.",
        "Compare algebraic equivalence over real numbers with step-by-step floating-point equivalence. Give a counterexample where reassociated recurrence evaluation changes the result.",
        "Can any useful time-parallel transform preserve the default strict evaluation order? Separate provably exact cases from approximations or different numerical contracts.",
        "Analyze transform setup, stability, latency, coefficient updates, block fragmentation and short-block costs. How do events invalidate a precomputed transition?",
        "Compare cross-time parallelism with cross-voice or cross-channel SIMD under equal semantics and setup knowledge. Which dependency bottleneck actually remains?",
        "Propose a bounded opt-in experiment with a declared input/coefficient domain and cumulative error criterion. Include near-unstable poles and rapid automation as disconfirming cases.",
    ],
    "Compare sequential and proposed transformed first-order recurrences on short and long blocks with constant coefficients, one event and per-sample coefficients. Request a strict counterexample plus a separate permitted-error experiment.",
    "Reject a claimed exact compiler speedup justified only by symbolic real-number equality, or an experiment that hides extra latency or altered coefficient timing.",
    ["langref", "vectorizers", "faust"])

add(21, "recognizing-user-defined-dsp", "Recognizing structure in user defined DSP",
    "D DSP fidelity and numerical algorithms", "Research",
    "Exploit meaningful arithmetic structure in user-authored oscillators, filters and waveshapers without replacing programs with a catalog of hard-coded sounds.",
    [
        "What patterns can a compiler soundly recognize in arbitrary arithmetic, pure functions and recurrences? Compare canonicalization, graph patterns and explicit semantic annotations.",
        "For phase accumulation, wrapping and filter updates, identify exact transformations and tempting algorithm replacements that alter aliasing, frequency response or state evolution.",
        "How can recognition survive function inlining and harmless syntax changes without relying on source names? Define proof obligations and a transparent fallback for near-miss patterns.",
        "Which higher-level operations should the language expose explicitly so the compiler can choose implementations legally? Keep language capability design separate from undocumented pattern substitution.",
        "Design conformance for discontinuities, exceptional values, negative or extreme frequencies, modulation, resets and long runs. Why does a pleasant short render not establish equivalence?",
        "Propose one original structure-recognition optimization and compare it with standard simplification. State which source edits should invalidate the transformation and how remarks explain that.",
    ],
    "Use three differently written but semantically matched phase recurrences and a deliberately similar recurrence with different wrap timing. Require the recognizer to accept only proved cases and measure the transformed native path.",
    "Reject a feature that needs a new Rust builtin for each sound, silently substitutes a different oscillator/filter algorithm, or claims anti-aliasing quality from a short waveform comparison.",
    ["faust", "langref", "alive2"])

add(22, "table-loads-and-interpolation", "Table loads and interpolation code generation",
    "D DSP fidelity and numerical algorithms", "Early",
    "Compile read-only audio tables and interpolation with explicit bounds, ownership and numerical semantics.",
    [
        "Specify table lifetime, mutability, sharing, alignment, index type and out-of-range behavior. Which facts can be represented in IR without inventing alias or range assumptions?",
        "Compare scalar loads, gathers, tiled voice grouping and replicated small tables. Include cache capacity and divergent voice indices when explaining likely performance.",
        "Define exact interpolation evaluation order and boundary extension for linear and higher-order forms. When is FMA or changing the interpolation algorithm a quality-policy choice?",
        "How can range analysis remove checks safely under modulated indices, exceptional values and table updates? Give a failed proof case requiring checked fallback.",
        "Analyze prefetching, constant tables, relocation and large-table packaging. Which lifecycle costs and memory protections must be handled outside the callback?",
        "Propose an index-locality-aware plan with bounded grouping overhead. Compare it with straightforward gather and include decorrelated indices as a falsification case.",
    ],
    "Use synthetic tables of 16/1024/65536 elements with coherent and independent indices, edge taps and exact event-time table changes. Test logical bounds and interpolation bits before measuring accesses and code.",
    "Reject a gain from fewer interpolation taps, unjustified inbounds/alignment metadata, out-of-bounds inactive lanes, or excluding table memory footprint.",
    ["langref", "vectorizers", "coff"])

add(23, "bounded-math-approximations", "Bounded mathematical approximations for audio",
    "D DSP fidelity and numerical algorithms", "Research",
    "Choose fast math implementations only when their domain, error and system-level behavior are explicitly allowed and verified.",
    [
        "Compare polynomial, rational, lookup and vector-library implementations for selected exp/log/trigonometric functions. Explain domain reduction and total cost rather than timing only the core polynomial.",
        "Define peak absolute, relative, ULP and application-relevant error metrics. Which sampled maxima are not certified bounds, and how can interval or other verified methods strengthen the evidence?",
        "Specify exceptional values, endpoints, discontinuities, overflow/underflow and fallback outside the permitted domain. Analyze SIMD fallback overhead and divergence.",
        "How do local approximation errors accumulate in envelopes, oscillators and nonlinear feedback? Include phase drift, stability, aliasing and long-duration recurrence tests.",
        "Give competitors equal approximation permission and describe a strict exact/default route. Avoid universal audibility thresholds or silently changing the source algorithm.",
        "Propose a range-aware implementation selection policy with proof obligations and bounded runtime dispatch. What uncertainty should force a conservative implementation?",
    ],
    "Select one concrete function and a declared synthetic input domain. Provide coefficient-generation methodology, independent verification steps, an out-of-domain control and a long feedback/modulation test. Do not fabricate coefficients or measured error.",
    "Reject an approximation supported only by a sparse sweep, lacking out-of-domain behavior, or reported as an exact backend gain.",
    ["langref", "faust", "vectorizers"])

add(24, "precision-and-stability", "Precision selection and numerical stability",
    "D DSP fidelity and numerical algorithms", "Research",
    "Evaluate mixed precision and storage changes as explicit numerical policies while protecting recurrent audio behavior.",
    [
        "Where might higher accumulator precision, lower storage precision or mixed precision improve cost or stability? Separate representation changes from legal optimization under the default f32 contract.",
        "Derive error sensitivity for a recurrence, a resonant filter and voice summation. Distinguish forward/backward error, bounded input domains and dynamically changing coefficients.",
        "What range and stability information may be inferred soundly from source, and what user annotations require runtime checks or a verified fallback?",
        "Analyze coefficient updates, state migration, subnormals, cancellation, saturation and chaotic feedback. Why can small one-step RMS error predict long-run behavior poorly?",
        "Design equally permitted precision experiments for LLVM, custom native and baseline implementations. Include memory bandwidth, conversions and code size, not only arithmetic throughput.",
        "Propose a conservative precision-selection procedure with independent validation. State when it should retain precision or increase it despite a local cost model.",
    ],
    "Use a decaying recurrence, near-unit-circle resonator and high-cancellation voice mix. Compare declared precision modes on long synthetic runs, coefficient jumps and resets, retaining error envelopes and stability failures.",
    "Reject implicit precision reduction, unsupported stability guarantees, or claims of inaudibility based on one amplitude threshold or short render.",
    ["langref", "faust", "benchmark"])

add(25, "polyphony-and-random-streams", "Polyphony semantics and deterministic random streams",
    "E Runtime and integration", "Early",
    "Preserve musical voice identity while compiling note allocation, release, stealing and random behavior efficiently.",
    [
        "Define note identity, voice identity, allocation, stealing and release ordering for simultaneous timestamped events. Which rules must be source-visible to make backend behavior reproducible?",
        "How should per-voice random streams be seeded, advanced and retained across lane movement and inactivity? Contrast deterministic streams with a shared generator whose ordering changes after vectorization.",
        "Specify retrigger, reset, sustain-like state, no-active-note processing and overlapping note identities. Which states may be reset and which must continue?",
        "Compare fixed-capacity pools, free lists and event-segment batching under bounded work and no callback allocation. Include deterministic overload and queue capacity behavior.",
        "How should typed IR represent voice-local versus shared/global state so optimizers cannot accidentally duplicate a shared effect or merge two distinct instances?",
        "Propose a source/IR conformance suite that tests voice semantics independently from oscillator quality and SIMD speed. Which controlled fault proves the suite detects identity loss?",
    ],
    "Use synthetic simultaneous note-ons, rapid steals, release tails, repeated IDs and independent random modulation. Compare scalar and regrouped/vector plans after uneven block fragmentation, including zero active voices.",
    "Reject a plan that changes random streams with lane assignment, drops arbitrary events on overload, or confuses zero audible voices with no required state work.",
    ["faust", "langref", "portaudio"])

add(26, "exact-silence-and-tail-analysis", "Exact silence and release tail analysis",
    "E Runtime and integration", "Early",
    "Eliminate truly irrelevant processing while distinguishing silent output from state that is safe to stop advancing.",
    [
        "Formalize zero input, zero current output, muted routing, inactive voice and quiescent state. Give an example where each superficially silent condition still needs computation.",
        "What conservative dataflow or state invariants justify exact skipping? Include feedback, oscillators, random streams, delayed samples and future route reactivation.",
        "Compare source-declared lifecycle rules with inferred activity analysis. Which promises can be verified and which are trusted host contracts requiring explicit boundaries?",
        "How should threshold-based release termination be expressed as an optional behavior policy? Separate error allowance and musical consequences from exact compilation.",
        "Design bounded activity tracking, wakeup invalidation and transition costs. Avoid spending more on the skip proof than on a tiny kernel.",
        "Propose an exact or explicitly approximate candidate and compare it with established voice activity gating. Identify the counterexample most likely to invalidate its claimed generality.",
    ],
    "Use a delayed impulse, self-oscillating feedback, a muted oscillator later unmuted, and a long release. Compare future state and output after reactivation; include zero-input blocks that should and should not be skipped.",
    "Reject any rule that infers permanent inactivity from one silent block, secretly resets state, or relabels threshold tail truncation as exact optimization.",
    ["faust", "langref", "alive2"])

add(27, "channels-and-shared-effects", "Channels and shared effect graph scheduling",
    "E Runtime and integration", "Early",
    "Compile multichannel and shared effects with lawful ordering, clear aliasing and predictable buffer use.",
    [
        "How should mono, stereo and wider channels appear in source and typed IR? Define channel identity, layout conversions and permitted sharing without treating channels as anonymous SIMD lanes.",
        "Compare per-channel, per-node and tiled execution schedules for feedforward chains and delayed feedback. What partial order captures all required state and buffer dependencies?",
        "Specify in-place versus disjoint processing, partial overlap rejection and shared effect identity. When do channels or voices alias the same state?",
        "Which reductions and routing sums must retain order under strict numerics? Show how a parallel graph schedule can alter floating-point mixing even with the same nodes.",
        "Analyze scratch lifetime, event segmentation and shared-effect execution when no voices are active but a tail remains.",
        "Propose a cache-local schedule or fusion plan with bounded planning cost. Compare it with a conventional topological block schedule on held-out graph shapes.",
    ],
    "Use a synthetic stereo cross-feedback delay, a diamond routing graph and several voices feeding one shared effect. Check channel/state identity, alias cases, long tails and fragmented event streams before timing.",
    "Reject duplicated shared state, reordered strict sums, unsafe overlap assumptions, or omission of effect tails in sparse-voice tests.",
    ["langref", "faust", "codegen"])

add(28, "deadline-and-contention-measurement", "Audio deadlines and contention measurement",
    "E Runtime and integration", "First",
    "Measure useful audio work and callback risk with enough evidence to distinguish throughput wins from worse real-time behavior.",
    [
        "Derive the reference block duration B/Fs and a smaller plugin budget with host headroom. Which callback work and lifecycle work should be measured separately?",
        "Specify median, dispersion, meaningful tail percentiles, observed maximum and deadline-miss reporting. How many observations and independent runs can actually resolve each claimed percentile?",
        "Design workloads for small blocks, event bursts, voice churn, cache pressure, multiple instances and compiler-worker contention. Why can offline throughput conceal harmful tails?",
        "Which process-local affinity or timing controls are appropriate, and which global power/security changes require separate authorization? Account for hybrid CPU core classes, migration and thermal drift.",
        "How should allocator instrumentation, import/call audits and source-level lifecycle inspection complement timing? Distinguish no observed allocation from proof of no blocking.",
        "Propose an experiment that tests the strongest alternative explanation for a speedup, including unfair warmup, timer overhead, omitted work or sampling bias.",
    ],
    "Provide a raw measurement schema and reduced matrix for 32/64/127/256 frames with idle versus bounded worker contention. Declare useful-output checks, sample counts, randomization and practical promotion criteria before any results.",
    "Reject a certified worst-case claim from finite observations, a p99.9 headline with insufficient samples, or a local throughput win that introduces unexplained deadline misses.",
    ["benchmark", "portaudio", "mca"])

add(29, "versioned-module-and-host-abi", "Versioned audio modules and host integration",
    "E Runtime and integration", "Early",
    "Design a production-facing module boundary that hosts can validate and prepare without recreating an existing audio framework.",
    [
        "Specify query, preparation, reset, processing, parameter/event delivery, state access and destruction with versioned requirements. Separate persistent state, scratch, code and table ownership.",
        "Compare an internal kernel ABI with a complete module ABI. Which adapters are needed for channel buffers, event segments and a plugin framework, and which services should remain host-owned?",
        "Define bounds, alignment, aliasing, error/status behavior, zero frames, sample-rate changes and deterministic overload. Which guarantees must be enforced before any state/audio writes?",
        "How should state schema, capability/version negotiation and module identity prevent incompatible reloads or cache artifacts? Separate raw storage layout from portable saved musical state.",
        "Audit preparation versus audio-thread paths for allocation, locks, I/O, lazy symbols, external calls, panics and destructors. Explain why a C-compatible ABI does not imply a C implementation.",
        "Create an integration request template for an existing framework with a minimal acceptance test and isolated harness fallback. What native hosting evidence is required beyond offline rendering?",
    ],
    "Describe a prepare/process/reset/release harness with two independent instances, exact event times, buffer violations and reprepare. Add a staged host adapter gate, explicitly leaving DAW loading and live callback evidence separate.",
    "Reject a module that allocates or loads lazily on first processing, claims plugin hosting from a WAV render, or silently duplicates framework lifecycle services.",
    ["x64", "portaudio", "coff"])

add(30, "safe-runtime-specialization", "Safe runtime specialization and state switching",
    "E Runtime and integration", "Later",
    "Design off-thread specialization and bounded publication while preserving coherent evolving audio state and executable lifetime.",
    [
        "Separate compilation, linking, validation, warming, publication and retirement. Which steps must complete off-thread before the callback can invoke a variant?",
        "Compare stable external state layouts with snapshot/migration between layouts. Why does a pointer swap or worker copy not solve concurrent state consistency?",
        "Design a bounded publication protocol at an explicitly supported boundary, with lifetime-safe code/state retirement. Discuss reference-count destruction, CAS retry loops and shutdown hazards.",
        "Analyze crossfade cost and state coherence when two engines run temporarily. Define a safe defer-to-inactive alternative when the transition cannot fit the declared budget.",
        "Specify debounce, cancellation, obsolete jobs, queue/worker limits, cache caps and failure fallback. Include rapid structural automation and multiple plugin instances.",
        "Propose a minimal state-switching stress experiment with falsifiable safety and musical continuity checks. Identify what requires genuine independent concurrency review before production.",
    ],
    "Use a continuously changing source-defined recurrence and two compatible variants, then a deliberate incompatible layout. Stress rapid requests, worker failure, shutdown and delayed retirement; verify exact state ownership and no callback compilation.",
    "Reject unbounded retry/reclamation, concurrent unsynchronized state copying, first-call dynamic loading, or an audible reset hidden behind specialization.",
    ["orc", "portaudio", "x64"])

add(31, "cpu-features-and-portability", "CPU feature selection and portable native targets",
    "F Discovery and compiler tooling", "Early",
    "Choose target variants and future portability boundaries without assuming the development CPU represents every user's audio machine.",
    [
        "Define a baseline Windows x64 instruction set and explain CPU plus OS support checks for wider vector/state features. Where must feature selection run to avoid callback-time initialization?",
        "Compare one generic artifact, compile-time target selection and prepared multiversion dispatch. Quantify code size, state-layout compatibility and dispatch overhead.",
        "How can narrower vectors or scalar paths win on low voice counts, sparse kernels or certain microarchitectures? Distinguish architecture capability from measured performance.",
        "What parts of audio IR and execution planning should remain target-neutral for a future ARM64 backend? Identify calling-convention, floating-point and vector assumptions that must stay in backend contracts.",
        "Design target metadata and loader rejection for incompatible CPU requirements. How should persisted caches behave after moving a project between machines?",
        "Propose a small cross-target conformance plan and label unavailable target execution honestly. What does successful cross-compilation establish, and what does it leave unknown?",
    ],
    "Compare a scalar/SSE2 baseline and an optional wider-vector variant over low and high occupancy, with explicit feature metadata. Include a simulated unsupported-feature load and an ARM64 design sketch without claiming execution.",
    "Reject a generic artifact containing unsupported instructions, runtime feature inference from old machine notes, or cross-compilation described as target-host validation.",
    ["x64", "vectorizers", "codegen"])

add(32, "artifact-integrity-and-reproducible-builds", "Artifact integrity and reproducible builds",
    "F Discovery and compiler tooling", "Early",
    "Make emitted modules reproducible and attributable so stale or corrupted artifacts cannot masquerade as a new compiler result.",
    [
        "Specify a semantic cache key including source/IR identity, compiler/backend versions, target features, numerical mode, pass configuration, table identity and structural specialization inputs.",
        "Compare exact binary reproducibility with semantic reproducibility when timestamps, paths or debug information vary. Which fields should be normalized or recorded rather than ignored?",
        "Design atomic publication and artifact locking for simultaneous builds and readers. How can a failed or cancelled build leave the previous valid module intact?",
        "What hashes, metadata checks, executable protections and loader validation are needed for local trusted artifacts? Distinguish integrity from authenticity and from safety of native behavior.",
        "Track encoder, object-writer, linker and helper provenance, dependencies and redistribution obligations. Do not infer commercial licensing or patent clearance from a successful build.",
        "Propose an experiment with corrupted objects, stale metadata, wrong-target variants and interrupted builds. Which failures should be detected before dynamic loading or callback use?",
    ],
    "Define a content-addressed synthetic build case, reproduce it twice, then change one cache-key input at a time. Test corruption and cancellation, recording source/plan/object/DLL hashes and the actual loaded artifact.",
    "Reject cache reuse across a numerical or target mismatch, partially published DLLs, unverifiable backend provenance, or claimed reproducibility based only on matching filenames.",
    ["coff", "orc", "codegen"])

add(33, "cost-models-and-held-out-workloads", "Cost models and held out audio workloads",
    "F Discovery and compiler tooling", "Research",
    "Calibrate useful planning decisions against measurements while preventing a cost model from overfitting a few attractive audio patches.",
    [
        "Which features predict dependency latency, useful SIMD lanes, spills, table/cache traffic, code size and call overhead? Distinguish measurable mechanisms from convenient but unsupported proxies.",
        "Compare analytic models, calibrated regression and small learned policies. What data volume, uncertainty and extrapolation checks are realistic for a young compiler?",
        "Design development/held-out splits by graph family, recurrence, voice count, event pattern and table footprint. Why is randomly splitting nearly identical patch variants inadequate?",
        "How should the model express uncertainty and choose a conservative fallback? Include hardware changes, unseen operations and stale calibration.",
        "Assess competing objectives such as median cost, observed tails, memory, compilation cost and complexity. Which constraints must remain hard rather than tradeable against speed?",
        "Propose an interpretable selection experiment with ablations. Require reporting prediction error and losing selections, not only successful policy choices.",
    ],
    "Train on small gain/filter/voice graphs, then hold out different fan-out patterns, odd counts and larger tables. Compare the selected plan with a fixed competent baseline and an oracle over a small enumerated plan set.",
    "Reject a claimed generalization from tuning and testing on the same workloads, a model that buys speed with weaker correctness, or aggregate results that hide critical regressions.",
    ["mca", "benchmark", "codegen"])

add(34, "bounded-autotuning-and-equality-saturation", "Bounded autotuning and equality saturation",
    "F Discovery and compiler tooling", "Research",
    "Explore better execution plans off-thread within a finite legal search space and preserve deterministic replay of every selected artifact.",
    [
        "Compare enumeration, beam search, equality saturation and local superoptimization for short audio kernels. Which technique fits layouts, fusion, vector widths or machine schedules?",
        "Define rewrite legality under strict floating point and state effects. Why do common real-algebra equalities or unrestricted e-graph merging produce invalid audio programs?",
        "Specify search budgets for time, memory, nodes, variants and verification. What bounded behavior and safe fallback should occur when the budget is exhausted?",
        "How should candidate correctness, compile/setup cost and measured execution be integrated without benchmarking invalid programs or selecting measurement noise?",
        "Design cache identity and deterministic replay for the winning plan, including search seed and proof/test evidence. Explain why tuning stays optional and outside audio callbacks.",
        "Propose a genuinely different but tractable search strategy and compare it against a strong established heuristic. Identify a graph family where the extra search effort should lose.",
    ],
    "Enumerate a small declared space of two layouts, three fusion cuts and two vector widths for a synthetic recurrence ensemble. Freeze the search budget, verify candidates first and test the selected plan on held-out events and inputs.",
    "Reject unbounded search, unsound rewrite sets, tuning in the callback, or a globally optimal claim without an explicitly finite exhaustive space and valid cost evidence.",
    ["egg", "alive2", "benchmark"])

add(35, "optimization-remarks-and-debugging", "Optimization remarks and native debugging",
    "F Discovery and compiler tooling", "Early",
    "Make the compiler explain its transformations and executed paths so sound changes, missed opportunities and backend faults can be investigated.",
    [
        "Design source-to-audio-IR-to-lowered-IR-to-machine mappings that survive inlining, state flattening, fusion and specialization. Which identities and spans should remain stable?",
        "What should optimization remarks say about preconditions, proof evidence, estimated benefit, rejected candidates and explicit fallback? Separate model predictions from measured results.",
        "Provide inspectable state layouts, frame bounds, numerical policies, target requirements and encoder provenance without leaking implementation details into a normal audio UI.",
        "How should pass disable switches and before/after artifacts enable reduction of a changed render? Include deterministic repro bundles with synthetic source and event data.",
        "Compare native stepping, IR evaluation traces and instruction audits for short kernels. Which debugging instrumentation changes performance or floating-point behavior and must stay out of timed builds?",
        "Propose an audit that detects calls, imports, illegal register clobbers, missing unwind metadata and unsupported instructions. What do static inspections fail to establish about actual hosting?",
    ],
    "Specify a compact remark schema and an investigation of a deliberately wrong state commit plus a hidden fallback attempt. Require an exact source span, plan diff, executed artifact identity and reduced reproduction for each.",
    "Reject remarks that claim proof without scope, decorative backend labels lacking provenance, or static audits presented as DAW/realtime execution evidence.",
    ["remarks", "codegen", "coff"])

add(36, "joint-audio-planning-research", "Original research in joint audio execution planning",
    "F Discovery and compiler tooling", "Research",
    "Find a scientifically credible opportunity beyond competent established methods by jointly selecting voice grouping, fusion, state layout and low-level scheduling.",
    [
        "Map the relevant prior art in audio compilers, polyhedral planning, graph fusion, register allocation and autotuning. Distinguish established techniques, adaptations, proposed contributions and reproduced contributions.",
        "Derive why independently selecting layout, fusion and grouping may miss a better combined plan. Provide a small graph with interacting spill, locality and lane-occupancy costs.",
        "Propose one original bounded planning mechanism with precise inputs, legality constraints, candidate space and objective. Compare it with the strongest established remedy rather than an intentionally weak baseline.",
        "Use Amdahl-style whole-workload accounting and compile/setup break-even to limit plausible impact. Which measurements could show the alleged bottleneck is not important enough?",
        "Design ablations and held-out cases separating high-level planning benefit from native instruction-selection benefit. Include sparse voices, churn, large tables and shared feedback as likely counterexamples.",
        "Define predeclared acceptance, disconfirmation and next decisions. How should a negative result refine the research program without hiding regressions or claiming novelty from unfamiliarity?",
    ],
    "Propose one smallest decisive experiment on synthetic recurrent voices feeding a shared effect, with a finite joint plan space and matched LLVM/custom-native inputs. Require raw-result schema, correctness gates, independent-review questions and a stop rule.",
    "Reject a universal speedup promise, added or multiplied overlapping gains, quality changes described as exact compilation, or novelty/patent claims unsupported by a prior-art search.",
    ["faust", "codegen", "vectorizers", "egg", "benchmark"])
