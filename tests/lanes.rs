// CL01 acceptance: llvm-lanes against the llvm backend and the reference evaluator, every output word and
// every state word after every call, under events, partitions, caller modes, lifecycle and generated programs.
use musicalqcompiler::{artifact::{self, Artifact, Backend}, compile,
    host::{Instance, ParameterEvent}, lanes::{self, Cond, Options, Place, Region}, plan::{Comparison, Instruction, Plan}, reference::Evaluator};
use std::path::{Path, PathBuf};

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const COMBOS: [Options; 9] = [
    Options::with(true, true, true, true), Options::with(true, true, false, true),
    Options::with(true, false, true, true), Options::with(true, false, false, true),
    Options::with(false, true, true, true), Options::with(false, true, false, true),
    Options::with(false, false, true, true), Options::with(false, false, false, true),
    Options::with(true, true, true, false)];

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL01"))
        .join("lanes").join(name)
}

fn build(plan: &Plan, backend: Backend, name: &str) -> Artifact {
    // Every option a combination can vary is in the folder name, so no two builds of one program share a DLL.
    let label = match backend {
        Backend::LlvmLanes(o) => format!("lanes-{}{}{}{}{}{}{}{}", o.lanes as u8, o.resident as u8, o.hoist as u8, o.skip as u8,
            if o.wide { "-wide" } else { "" }, if o.blocks { "" } else { "-noblocks" }, if o.selects { "-selects" } else { "" },
            if o.guard_min == Options::ALL.guard_min { String::new() } else { format!("-g{}", o.guard_min) }),
        b => b.name().into() };
    let built = artifact::build(plan, backend, &directory(&format!("{name}-{label}")), 3).unwrap_or_else(|e| panic!("{name} {label}: {e}"));
    // A guarded build that failed and was rebuilt without guards is correct but hides a planner bug: refuse it here.
    if let Backend::LlvmLanes(_) = backend {
        let report = std::fs::read_to_string(built.dll.with_extension("lanes.txt")).unwrap();
        assert!(!report.contains(musicalqcompiler::llvm_lanes::GUARDS_FAILED), "{name} {label}: {report}");
    }
    built
}

fn load(artifact: &Artifact, rate: f32) -> Instance { unsafe { Instance::load(&artifact.dll, &artifact.plan, rate).unwrap() } }

fn mxcsr() -> u32 { let mut value = 0; unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut value, options(nostack, preserves_flags)); } value }
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack)); }

fn nan(word: u32) -> bool { word & 0x7fffffff > 0x7f800000 }
/// Exact words, except that F32 NaNs compare by class (the compiler contract for arithmetic NaNs).
fn same(actual: u32, expected: u32, float: bool) -> bool { actual == expected || (float && nan(actual) && nan(expected)) }

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 }
    fn below(&mut self, n: usize) -> usize { self.next() as usize % n }
    fn chance(&mut self, percent: u32) -> bool { self.next() % 100 < percent }
    fn unit(&mut self) -> f32 { (self.next() >> 8) as f32 / 16_777_216.0 }
}

/// A scenario: per call, its frame count and its events; the same stream for every backend.
fn scenario(plan: &Plan, rng: &mut Rng, calls: usize, special: bool) -> Vec<(usize, Vec<ParameterEvent>)> {
    let parameters = plan.parameter_initial.len();
    (0..calls).map(|_| {
        let frames = match rng.below(6) { 0 => 1, 1 => 1 + rng.below(7), 2 => 64, 3 => 256, 4 => 1 + rng.below(512), _ => 4096 };
        let mut events = Vec::new();
        if parameters > 0 {
            let mut offsets: Vec<u32> = (0..rng.below(6)).map(|_| rng.below(frames) as u32).collect();
            offsets.sort_unstable();
            for offset in offsets {
                let value = if special && rng.chance(20) {
                    f32::from_bits([0x7fc0_0000, 0xffc0_1234, 0x7f80_0000, 0xff80_0000, 0x0000_0001, 0x8000_0000, 0x0080_0000, 0x7f7f_ffff][rng.below(8)])
                } else { match rng.below(4) { 0 => 0.0, 1 => 1.0, 2 => rng.unit() * 2000.0, _ => rng.unit() * 2.0 - 0.5 } };
                events.push(ParameterEvent { offset, parameter: rng.below(parameters) as u32, value });
            }
        }
        (frames, events)
    }).collect()
}

fn input(plan: &Plan, frames: usize, salt: usize) -> Vec<f32> {
    if !plan.has_input { return vec![0.0; frames]; }
    (0..frames).map(|i| ((i * 7919 + salt * 104_729) % 2003) as f32 / 1001.0 - 1.0).collect()
}

/// Run one scenario; returns every output word and the state after each call.
fn run(instance: &mut Instance, plan: &Plan, calls: &[(usize, Vec<ParameterEvent>)], mode: u32) -> (Vec<u32>, Vec<Vec<u32>>) {
    let (mut words, mut states) = (Vec::new(), Vec::new());
    for (k, (frames, events)) in calls.iter().enumerate() {
        let x = input(plan, *frames, k);
        let mut y = vec![0.0f32; *frames];
        let old = mxcsr();
        unsafe { set_mxcsr(mode); }
        // Odd calls of programs with an input run in place (input and output one buffer), as the raw ABI allows.
        let result = if plan.has_input && k % 2 == 1 { y.copy_from_slice(&x); instance.process_in_place(&mut y, events) }
            else { instance.process_events(&x, &mut y, events) };
        let after = mxcsr();
        unsafe { set_mxcsr(old); }
        result.unwrap();
        assert_eq!(after, mode, "caller MXCSR not restored");
        words.extend(y.iter().map(|v| v.to_bits()));
        states.push(instance.state().to_vec());
    }
    (words, states)
}

/// The same stream through the reference evaluator, one tick at a time.
fn reference(plan: &Plan, calls: &[(usize, Vec<ParameterEvent>)], rate: f32) -> (Vec<u32>, Vec<Vec<u32>>) {
    let mut evaluator = Evaluator::new(plan);
    let (mut words, mut states) = (Vec::new(), Vec::new());
    for (k, (frames, events)) in calls.iter().enumerate() {
        let x = input(plan, *frames, k);
        let mut next = 0;
        for (i, sample) in x.iter().enumerate() {
            while next < events.len() && events[next].offset as usize == i {
                evaluator.parameters_mut()[events[next].parameter as usize] = events[next].value; next += 1;
            }
            words.push(evaluator.tick(plan, *sample, rate).to_bits());
        }
        states.push(evaluator.state().iter().map(|v| v.to_bits()).collect());
    }
    (words, states)
}

fn compare(plan: &Plan, label: &str, actual: &(Vec<u32>, Vec<Vec<u32>>), expected: &(Vec<u32>, Vec<Vec<u32>>)) {
    let floats = plan.persistent_types().unwrap();
    assert_eq!(actual.0.len(), expected.0.len(), "{label}: frame count");
    for (i, (a, e)) in actual.0.iter().zip(&expected.0).enumerate() {
        assert!(same(*a, *e, true), "{label}: output frame {i}: {a:08x} != {e:08x}");
    }
    for (call, (a, e)) in actual.1.iter().zip(&expected.1).enumerate() {
        for (slot, (x, y)) in a.iter().zip(e).enumerate() {
            assert!(same(*x, *y, floats[slot] == musicalqcompiler::plan::ScalarType::F32), "{label}: call {call} state {slot}: {x:08x} != {y:08x}");
        }
    }
}

/// Option combinations against llvm and the reference evaluator, over `scenarios` random streams.
fn check(source: &str, name: &str, scenarios: usize, seed: u64, combos: &[Options]) -> Plan {
    check_plan(compile(source, None).unwrap_or_else(|e| panic!("{name}: {e}")), name, scenarios, seed, combos)
}

/// Artifact-name prefix for a test's builds. Tests run in parallel, and Windows cannot rebuild a DLL another test has
/// loaded, so wide runs of a shared helper must not share a baseline's folder with the SSE2 runs.
fn tag(combos: &[Options]) -> String {
    let guards = combos.iter().any(|o| !o.blocks || o.selects || o.guard_min != Options::ALL.guard_min);
    format!("{}{}", if combos.iter().any(|o| o.wide) { "wide-" } else { "" }, if guards { "guards-" } else { "" })
}

fn check_plan(plan: Plan, name: &str, scenarios: usize, seed: u64, combos: &[Options]) -> Plan {
    let name = &format!("{}{name}", tag(combos));
    let baseline = build(&plan, Backend::Llvm, name);
    let lanes: Vec<(Options, Artifact)> = combos.iter().map(|o| (*o, build(&plan, Backend::LlvmLanes(*o), name))).collect();
    let mut rng = Rng(seed | 1);
    for s in 0..scenarios {
        let count = 3 + rng.below(5);
        let calls = scenario(&plan, &mut rng, count, s % 2 == 1);
        let rate = [8000.0, 44100.0, 48000.0, 96000.0, 192000.0][s % 5];
        let mode = MODES[s % MODES.len()];
        let expected = run(&mut load(&baseline, rate), &plan, &calls, mode);
        compare(&plan, &format!("{name} scenario {s} reference"), &reference(&plan, &calls, rate), &expected);
        for (options, artifact) in &lanes {
            let actual = run(&mut load(artifact, rate), &plan, &calls, mode);
            compare(&plan, &format!("{name} scenario {s} {}", options.name()), &actual, &expected);
        }
    }
    plan
}

/// poly.aud's voice with `count` voices.
fn poly(count: usize) -> String {
    include_str!("fixtures/lanes/poly.aud").replace("voices v: Voice[8];", &format!("voices v: Voice[{count}];"))
}

/// Typed random programs: a voice processor and a parent that calls its group, all in source text.
struct Generator { rng: Rng, f32s: Vec<String>, i32s: Vec<String>, bools: Vec<String> }

impl Generator {
    fn literal(&mut self) -> String {
        match self.rng.below(8) { 0 => "0.0".into(), 1 => "1.0".into(), 2 => "0.5".into(), 3 => "2.0".into(),
            4 => format!("(0.0 - {:.4})", self.rng.unit() * 2.0), _ => format!("{:.4}", self.rng.unit() * 3.0) }
    }
    fn initializer(&mut self) -> String { format!("{:.4}", self.rng.unit() * 2.0) }
    fn f32(&mut self, depth: usize) -> String {
        if depth == 0 || self.rng.chance(25) {
            return if self.f32s.is_empty() || self.rng.chance(20) { self.literal() } else { self.f32s[self.rng.below(self.f32s.len())].clone() };
        }
        match self.rng.below(14) {
            0 => format!("({} + {})", self.f32(depth - 1), self.f32(depth - 1)),
            1 => format!("({} - {})", self.f32(depth - 1), self.f32(depth - 1)),
            2 | 3 => format!("({} * {})", self.f32(depth - 1), self.f32(depth - 1)),
            4 => format!("({} / {})", self.f32(depth - 1), self.f32(depth - 1)),
            5 => format!("(-{})", self.f32(depth - 1)),
            6 | 7 => format!("select({}, {}, {})", self.boolean(depth - 1), self.f32(depth - 1), self.f32(depth - 1)),
            8 => format!("to_f32({})", self.i32(depth - 1)),
            9 => format!("{}({})", ["sin2pi", "tanh", "exp2", "sin", "exp", "tan"][self.rng.below(6)], self.f32(depth - 1)),
            _ => format!("({} * 0.5 + {})", self.f32(depth - 1), self.f32(depth - 1)),
        }
    }
    fn i32(&mut self, depth: usize) -> String {
        if depth == 0 || self.rng.chance(30) {
            return if self.i32s.is_empty() || self.rng.chance(30) { format!("{}", self.rng.below(24) as i32 - 4) } else { self.i32s[self.rng.below(self.i32s.len())].clone() };
        }
        match self.rng.below(6) {
            0 => format!("({} + {})", self.i32(depth - 1), self.i32(depth - 1)),
            1 => format!("({} - {})", self.i32(depth - 1), self.i32(depth - 1)),
            2 => format!("({} * {})", self.i32(depth - 1), self.i32(depth - 1)),
            3 => format!("(-{})", self.i32(depth - 1)),
            _ => format!("select({}, {}, {})", self.boolean(depth - 1), self.i32(depth - 1), self.i32(depth - 1)),
        }
    }
    fn boolean(&mut self, depth: usize) -> String {
        if depth == 0 || self.rng.chance(20) {
            return if self.bools.is_empty() || self.rng.chance(40) { ["true", "false"][self.rng.below(2)].into() } else { self.bools[self.rng.below(self.bools.len())].clone() };
        }
        let compare = ["<", "<=", ">", ">=", "==", "!="][self.rng.below(6)];
        match self.rng.below(7) {
            0 | 1 => format!("({} {compare} {})", self.f32(depth - 1), self.f32(depth - 1)),
            2 => format!("({} {compare} {})", self.i32(depth - 1), self.i32(depth - 1)),
            3 => format!("({} && {})", self.boolean(depth - 1), self.boolean(depth - 1)),
            4 => format!("({} || {})", self.boolean(depth - 1), self.boolean(depth - 1)),
            5 => format!("(!{})", self.boolean(depth - 1)),
            _ => format!("select({}, {}, {})", self.boolean(depth - 1), self.boolean(depth - 1), self.boolean(depth - 1)),
        }
    }

    fn program(seed: u64) -> String {
        let mut g = Generator { rng: Rng(seed * 0x9e37_79b9_7f4a_7c15 | 1), f32s: Vec::new(), i32s: Vec::new(), bools: Vec::new() };
        let voices = [2, 3, 4, 5, 6, 7, 8, 9, 12, 13][g.rng.below(10)];
        let input = g.rng.chance(40);
        let mut text = String::from("processor Voice {\n");
        if input { text.push_str("    input x: f32;\n"); }
        for i in 0..1 + g.rng.below(3) { text.push_str(&format!("    note n{i}: f32 = {};\n", g.initializer())); g.f32s.push(format!("n{i}")); }
        for i in 0..g.rng.below(3) { text.push_str(&format!("    param p{i}: f32 = {};\n", g.initializer())); g.f32s.push(format!("p{i}")); }
        let mut states = Vec::new();
        for i in 0..1 + g.rng.below(5) {
            let ty = ["f32", "f32", "i32", "bool"][g.rng.below(4)];
            let initial = match ty { "f32" => g.initializer(), "i32" => format!("{}", g.rng.below(9)), _ => "false".into() };
            text.push_str(&format!("    state s{i}: {ty} = {initial};\n"));
            match ty { "f32" => g.f32s.push(format!("s{i}")), "i32" => g.i32s.push(format!("s{i}")), _ => g.bools.push(format!("s{i}")) }
            states.push((format!("s{i}"), ty));
        }
        text.push_str("    output y: f32;\n");
        if g.rng.chance(60) { let rest = g.boolean(2); text.push_str(&format!("    rest when {rest};\n")); }
        if input { g.f32s.push("x".into()); }
        text.push_str("    process {\n");
        for i in 0..g.rng.below(5) {
            let (kind, expression) = match g.rng.below(4) { 0 => ("i", g.i32(3)), 1 => ("b", g.boolean(3)), _ => ("f", g.f32(3)) };
            text.push_str(&format!("        let l{i} = {expression};\n"));
            match kind { "i" => g.i32s.push(format!("l{i}")), "b" => g.bools.push(format!("l{i}")), _ => g.f32s.push(format!("l{i}")) }
        }
        let output = g.f32(3);
        text.push_str(&format!("        y = {output};\n"));
        for (name, ty) in &states {
            if g.rng.chance(85) {
                let value = match *ty { "f32" => g.f32(3), "i32" => g.i32(3), _ => g.boolean(3) };
                text.push_str(&format!("        {name} <- {value};\n"));
            }
        }
        text.push_str("    }\n}\n\nprocessor Group {\n");
        if input { text.push_str("    input x: f32;\n"); }
        text.push_str(&format!("    voices v: Voice[{voices}];\n    param level: f32 = 0.75;\n    state memory: f32 = 0.0;\n    output y: f32;\n    process {{\n"));
        // Half the parents add after the mix (`mix + ...`), which extends the fold the planner must cut back.
        let tail = if g.rng.chance(50) { "mix * level + memory" } else { "mix + memory * level" };
        text.push_str(&format!("        let mix = v({});\n        y = {tail};\n        memory <- mix * 0.25;\n    }}\n}}\n", if input { "x" } else { "" }));
        text
    }
}

const MAIN: [Options; 3] = [Options::ALL, Options { skip: false, ..Options::ALL }, Options::with(true, false, false, false)];

#[test]
fn poly_packs_four_voices_per_vector_at_every_count_and_matches_llvm() {
    for (count, vectors) in [(1, 0), (2, 1), (3, 1), (4, 1), (5, 1), (6, 2), (7, 2), (8, 2), (9, 2), (12, 3), (13, 3), (16, 4)] {
        let combos: &[Options] = if count == 8 { &COMBOS } else { &MAIN };
        let plan = check(&poly(count), &format!("poly{count}"), if count == 8 { 8 } else { 3 }, count as u64, combos);
        let lane = lanes::plan(&plan, Options::ALL).unwrap();
        assert_eq!(lane.vectors, vectors, "poly{count}: {}", lane.dump());
        let packed = lane.place.iter().filter(|p| **p != Place::Scalar).count();
        let packed_voices = if count < 2 { 0 } else if count % 4 == 1 { count - 1 } else { count };
        assert_eq!(packed, packed_voices * 254, "poly{count} packed values");
        assert_eq!(lane.states.len(), vectors * 8, "poly{count} lane states");
    }
}

#[test]
fn corpus_matches_llvm_and_reference_under_every_option_combination() {
    let corpus = [
        ("gain", include_str!("../examples/gain.aud")), ("decay", include_str!("../examples/decay.aud")),
        ("recurrence", include_str!("../examples/recurrence.aud")), ("conditional", include_str!("../examples/conditional.aud")),
        ("conditional_tone", include_str!("../examples/conditional_tone.aud")), ("accumulator", include_str!("../examples/accumulator.aud")),
        ("cooperation_effect", include_str!("../examples/cooperation_effect.aud")), ("integer_pulse", include_str!("../examples/integer_pulse.aud")),
        ("pressure", include_str!("../examples/pressure.aud")), ("math_voice", include_str!("../examples/math_voice.aud")),
        ("bell", include_str!("fixtures/lanes/bell.aud")), ("drive", include_str!("fixtures/lanes/drive.aud")),
        ("svf", include_str!("fixtures/lanes/svf.aud")), ("tone", include_str!("fixtures/lanes/tone.aud")),
        ("leaky", include_str!("fixtures/lanes/leaky.aud")), ("dbgain", include_str!("fixtures/lanes/dbgain.aud")),
        ("composed", include_str!("fixtures/lanes/composed.aud")),
    ];
    for (k, (name, source)) in corpus.iter().enumerate() {
        let plan = check(source, name, 6, 1000 + k as u64, &COMBOS);
        let lane = lanes::plan(&plan, Options::ALL).unwrap();
        if *name == "math_voice" { assert_eq!(lane.vectors, 1, "{}", lane.dump()); }
    }
}

#[test]
fn generated_voice_programs_match_llvm_and_reference() {
    generated(&MAIN);
}

fn generated(combos: &[Options]) {
    let (mut compiled, mut packed, mut failures, mut baseline_refused) = (0, 0, Vec::new(), Vec::new());
    for seed in 1..=160u64 {
        let source = Generator::program(seed);
        let Ok(plan) = compile(&source, None) else { failures.push(seed); continue };
        compiled += 1;
        // A program the llvm baseline refuses (its block frame needs a stack probe) is checked against the module's own
        // tick path and the evaluator instead.
        if let Err(error) = artifact::build(&plan, Backend::Llvm, &directory(&format!("{}generated{seed}-probe", tag(combos))), 3) {
            eprintln!("generated{seed}: llvm baseline refused ({error}); checked against the tick path");
            baseline_refused.push(seed);
            check_tick(plan.clone(), &format!("generated{seed}"), 2, seed, combos);
        } else {
            check(&source, &format!("generated{seed}"), 2, seed, combos);
        }
        let lane = lanes::plan(&plan, combos[0]).unwrap();
        if lane.vectors > 0 { packed += 1; } else { eprintln!("generated{seed} stayed scalar: {:?}", lane.remarks); }
    }
    eprintln!("generated programs: {compiled} compiled and checked, {packed} packed, frontend rejected {failures:?}, llvm baseline refused (checked against the tick path) {baseline_refused:?}");
    assert!(compiled >= 140, "the generator should produce valid programs: {failures:?}");
    assert!(baseline_refused.len() * 10 <= compiled, "the llvm baseline refused too many: {baseline_refused:?}");
    assert!(packed * 10 >= compiled * 9, "most generated groups should pack: {packed}/{compiled}");
}

#[test]
fn lane_plan_proves_isomorphism_and_keeps_unlike_folds_scalar() {
    // Two identical oscillators summed by hand from +0.0: packed without any voice metadata.
    let twins = "processor Osc { param f: f32 = 440.0; state p: f32 = 0.0; output y: f32; process { y = sin2pi(p); let n = p + f / sample_rate; p <- select(n >= 1.0, n - 1.0, n); } }\n\
        processor Twins { node a: Osc; node b: Osc; output y: f32; process { y = 0.0 + a() + b(); } }";
    let plan = check(twins, "twins", 4, 77, &COMBOS);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert_eq!(lane.vectors, 1, "{}", lane.dump());
    // Unlike voices in one fold stay scalar, with the reason recorded.
    let unlike = "processor A { state p: f32 = 0.0; output y: f32; process { y = p; p <- p + 0.25; } }\n\
        processor B { state q: f32 = 1.0; output y: f32; process { y = q * q; q <- q * 0.5; } }\n\
        processor Unlike { node a: A; node b: B; output y: f32; process { y = 0.0 + a() + b(); } }";
    let plan = check(unlike, "unlike", 4, 78, &COMBOS);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert_eq!(lane.vectors, 0);
    assert!(lane.remarks.iter().any(|r| r.starts_with("scalar: fold of 2 voices")), "{:?}", lane.remarks);
    // Same size and positions, different operation (+ against -): only the operation check refuses it.
    let operation = "processor A { state p: f32 = 0.25; output y: f32; process { y = p + 1.0; p <- p * 0.5; } }\n\
        processor B { state q: f32 = 0.75; output y: f32; process { y = q - 1.0; q <- q * 0.5; } }\n\
        processor Operation { node a: A; node b: B; output y: f32; process { y = 0.0 + a() + b(); } }";
    // Same operations, operands swapped in one voice: only the operand-alignment check refuses it.
    let order = "processor A { param k: f32 = 0.5; state p: f32 = 0.25; output y: f32; process { let d = k; let e = p; y = d - e; p <- p * 0.5; } }\n\
        processor B { param k: f32 = 0.5; state q: f32 = 0.75; output y: f32; process { let d = k; let e = q; y = e - d; q <- q * 0.5; } }\n\
        processor Order { node a: A; node b: B; output y: f32; process { y = 0.0 + a() + b(); } }";
    for (name, source) in [("operation", operation), ("order", order)] {
        let plan = check(source, name, 4, 79, &COMBOS);
        let lane = lanes::plan(&plan, Options::ALL).unwrap();
        assert_eq!(lane.vectors, 0, "{name}: {}", lane.dump());
        assert!(lane.remarks.iter().any(|r| r.starts_with("scalar: fold of 2 voices")), "{name}: {:?}", lane.remarks);
    }
    // A hand-written rest gate whose voices' commits are NOT gated by it: lanes yes, skipping no. With the rests
    // computed before the fold's +0.0 they are the parent's values (CL05), not a lane class: no skip, for that reason.
    let gated = "processor Osc { param f: f32 = 440.0; state p: f32 = 0.0; output y: f32; process { y = sin2pi(p); let n = p + f / sample_rate; p <- select(n >= 1.0, n - 1.0, n); } }\n\
        processor Gated { node a: Osc; node b: Osc; param ma: f32 = 1.0; param mb: f32 = 1.0; output y: f32;\n\
        process { let ra = ma > 0.5; let rb = mb > 0.5; let s0 = 0.0; let s1 = select(ra, s0, s0 + a()); y = select(rb, s1, s1 + b()); } }";
    let plan = check(gated, "gated", 8, 81, &COMBOS);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert_eq!((lane.vectors, lane.skips.len()), (1, 0), "{}", lane.dump());
    assert!(lane.remarks.iter().any(|r| r.contains("rest is not one class of this vector")), "{:?}", lane.remarks);
    // With the +0.0 first, the rests are a lane class, and only the commit proof refuses the skip.
    let gated_late = gated.replace("let ra = ma > 0.5; let rb = mb > 0.5; let s0 = 0.0;", "let s0 = 0.0; let ra = ma > 0.5; let rb = mb > 0.5;");
    let plan = check(&gated_late, "gated-late", 8, 84, &COMBOS);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert_eq!((lane.vectors, lane.skips.len()), (1, 0), "{}", lane.dump());
    assert!(lane.remarks.iter().any(|r| r.contains("not committed as select(rest, old, new)")), "{:?}", lane.remarks);
    // A Plan whose voice output, nonzero at rest, is also read outside its fold: a wrong skip changes the output.
    let source = "processor V { note on: f32 = 0.0; state s: f32 = 0.0; output y: f32; rest when on == 0.0; process { y = s + 1.0; s <- s + 0.5; } }\n\
        processor G { voices v: V[4]; output y: f32; process { y = v(); } }";
    let output0 = musicalqlang::compile(source, None).unwrap().voices[0].voices[0].outputs[0];
    let mut plan = compile(source, None).unwrap();
    let old = plan.output;
    plan.values.push(musicalqcompiler::plan::Located { instruction: musicalqcompiler::plan::Instruction::Binary(musicalqcompiler::plan::Arithmetic::Add, old, output0), span: Default::default() });
    plan.output = plan.values.len() - 1;
    let plan = check_plan(plan, "leaked-nonzero-output", 12, 83, &MAIN);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert_eq!((lane.vectors, lane.skips.len()), (1, 0), "{}", lane.dump());
    // The same on poly: lanes yes, skipping that vector no.
    let mut plan = compile(&poly(8), None).unwrap();
    let output0 = lanes::plan(&plan, Options::ALL).unwrap().classes.iter().find(|c| c.members.contains(&202)).map(|_| 202).unwrap();
    let old = plan.output;
    plan.values.push(musicalqcompiler::plan::Located { instruction: musicalqcompiler::plan::Instruction::Binary(musicalqcompiler::plan::Arithmetic::Add, old, output0), span: Default::default() });
    plan.output = plan.values.len() - 1;
    let plan = check_plan(plan, "leaked-output", 6, 82, &MAIN);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert_eq!((lane.vectors, lane.skips.len()), (2, 1), "{}", lane.dump());
    assert!(lane.remarks.iter().any(|r| r.contains("is used besides its fold addition")), "{:?}", lane.remarks);
    // Disabling lanes records it and packs nothing.
    let plan = compile(&poly(8), None).unwrap();
    let off = lanes::plan(&plan, Options { lanes: false, ..Options::ALL }).unwrap();
    assert!(off.classes.is_empty() && off.remarks.iter().any(|r| r == "lanes disabled"));
}

#[test]
fn every_vector_comparison_matches_at_equality_signed_zero_subnormal_nan_and_infinity() {
    // Events set the notes to 0.0 and 1.0 a quarter of the time each, and odd scenarios to NaN, infinities,
    // signed zero and subnormals, so equal, DAZ-equal and unordered operands all reach every packed predicate.
    let source = "processor Compare {\n    note a: f32 = 0.0;\n    note b: f32 = 0.0;\n    state s: f32 = 1.0;\n    state t: f32 = 0.0;\n    output y: f32;\n\
        process {\n        let w = select(a <= b, 1.0, 0.0) + select(a < b, 2.0, 0.0) + select(a >= b, 4.0, 0.0) + select(a > b, 8.0, 0.0) + select(a == b, 16.0, 0.0) + select(a != b, 32.0, 0.0);\n\
        let v = select(s <= a, 64.0, 0.0) + select(s < b, 128.0, 0.0) + select(t >= s, 256.0, 0.0) + select(t > a, 512.0, 0.0) + select(t == b, 1024.0, 0.0) + select(s != t, 2048.0, 0.0);\n\
        y = w + v;\n        s <- select(t <= s, b, a);\n        t <- t + 0.5;\n    }\n}\n\
        processor Matrix { voices v: Compare[7]; output y: f32; process { y = v(); } }";
    let plan = check(source, "compare-matrix", 24, 80, &COMBOS);
    assert_eq!(lanes::plan(&plan, Options::ALL).unwrap().vectors, 2);
}

#[test]
fn rest_skipping_matches_through_note_on_release_idle_and_retrigger() {
    rest_skipping(&[8, 6, 9, 16], &MAIN);
}

fn rest_skipping(counts: &[usize], combos: &[Options]) {
    // poly.aud's parameters: on, off, pitch, velocity per voice, then attack, decay, sustain, release, brightness.
    for &count in counts {
        let source = poly(count);
        let plan = compile(&source, None).unwrap();
        let lane = lanes::plan(&plan, combos[0]).unwrap();
        assert_eq!(lane.skips.len(), lane.vectors, "poly{count}: every vector should be skippable: {:?}", lane.remarks);
        let shared = 4 * count as u32;
        let e = |offset: u32, parameter: u32, value: f32| ParameterEvent { offset, parameter, value };
        let note = |voice: u32, field: u32| 4 * voice + field;
        let calls: Vec<(usize, Vec<ParameterEvent>)> = vec![
            (300, vec![e(0, shared, 0.0002), e(0, shared + 1, 0.0004), e(0, shared + 3, 0.0005),
                e(10, note(1, 2), 330.0), e(10, note(1, 3), 0.7), e(10, note(1, 0), 1.0)]),
            (256, vec![e(5, note(1, 1), 1.0), e(7, note(5 % count as u32, 3), 0.6), e(7, note(5 % count as u32, 0), 1.0)]),
            (1000, vec![e(400, note(5 % count as u32, 1), 1.0)]),
            (64, vec![]),
            (4096, vec![]),
            (7, vec![e(3, note(0, 3), 0.4), e(3, note(0, 0), 1.0), e(3, note(count as u32 - 1, 3), 0.9), e(3, note(count as u32 - 1, 0), 1.0)]),
            (513, vec![e(200, note(1, 0), 2.0), e(300, note(0, 1), 1.0)]),
            (2048, vec![e(0, note(count as u32 - 1, 1), 1.0)]),
        ];
        let baseline = build(&plan, Backend::Llvm, &format!("{}rest{count}", tag(combos)));
        for (s, mode) in [0x9fc0u32, 0x1f80].into_iter().enumerate() {
            let expected = run(&mut load(&baseline, 48000.0), &plan, &calls, mode);
            if s == 0 { compare(&plan, &format!("rest{count} reference"), &reference(&plan, &calls, 48000.0), &expected); }
            for &options in combos {
                let artifact = build(&plan, Backend::LlvmLanes(options), &format!("{}rest{count}", tag(combos)));
                compare(&plan, &format!("rest{count} {}", options.name()), &run(&mut load(&artifact, 48000.0), &plan, &calls, mode), &expected);
            }
        }
        // Both released voices must be back at idle (stage 0) after the third call, so whole vectors rest again.
        let states = run(&mut load(&baseline, 48000.0), &plan, &calls, 0x9fc0).1;
        assert!(states[0][8] != 0 && states[2][8] == 0 && states[2][40] == 0, "poly{count}: voice 1 and voice 5 stages {:?}", (states[0][8], states[2][8], states[2][40]));
    }
}

/// n instances of one oscillator, each output also stored by the parent and read back next frame: scalar State
/// reads of lane-carried slots at every lane, padding and a lone remainder voice (independent review, major finding).
fn parent_reads(n: usize) -> String {
    let mut text = String::from("processor Osc { param f: f32 = 440.0; state p: f32 = 0.0; output y: f32; process { y = sin2pi(p); let n = p + f / sample_rate; p <- select(n >= 1.0, n - 1.0, n); } }\nprocessor Top {\n");
    for k in 0..n { text.push_str(&format!("    node n{k}: Osc;\n    state l{k}: f32 = 0.0;\n")); }
    text.push_str("    output y: f32;\n    process {\n");
    for k in 0..n { text.push_str(&format!("        let o{k} = n{k}();\n")); }
    text.push_str(&format!("        let mix = 0.0{};\n", (0..n).map(|k| format!(" + o{k}")).collect::<String>()));
    text.push_str(&format!("        y = mix{};\n", (0..n).map(|k| format!(" + l{k} * {}.0", k + 2)).collect::<String>()));
    for k in 0..n { text.push_str(&format!("        l{k} <- o{k};\n")); }
    text.push_str("    }\n}\n");
    text
}

#[test]
fn parent_reads_of_lane_carried_state_match_at_every_lane() {
    parent_reads_at(&[(2, 1), (3, 1), (5, 1), (6, 2)], &COMBOS);
}

fn parent_reads_at(cases: &[(usize, usize)], combos: &[Options]) {
    for &(n, vectors) in cases {
        let plan = check(&parent_reads(n), &format!("parent-reads{n}"), 6, 90 + n as u64, combos);
        let lane = lanes::plan(&plan, combos[0]).unwrap();
        assert_eq!(lane.vectors, vectors, "{}", lane.dump());
        // The parent's l-slots are write-only lane states; its scalar reads of them extract live lanes.
        let scalar_reads = plan.values.iter().enumerate().filter(|(i, v)| lane.place[*i] == Place::Scalar
            && matches!(v.instruction, musicalqcompiler::plan::Instruction::State(s) if lane.lane_slot.contains_key(&s))).count();
        assert!(scalar_reads >= n.min(4), "parent-reads{n}: {scalar_reads} scalar reads of lane-carried slots: {}", lane.dump());
    }
}

#[test]
fn selection_and_negation_transport_nan_payloads_exactly() {
    transport(&COMBOS);
}

fn transport(combos: &[Options]) {
    // NaNs that only move through select and negation must keep their exact bits (ARCHITECTURE.md), not just their class.
    let source = "processor T { note a: f32 = 1.0; note b: f32 = 2.0; state s: f32 = 0.0; state t: f32 = 0.0; output y: f32;\n\
        process { y = select(a < b, a, -b); s <- select(a == a, -a, b); t <- select(s != s, s, t); } }\n\
        processor G { voices v: T[5]; output y: f32; process { y = select(true, v(), 0.0); } }";
    let plan = compile(source, None).unwrap();
    let words = [0x7f80_0001u32, 0xff80_1234, 0x7fc0_00ab, 0xffc1_2345, 0x0000_0001, 0x8000_0000, 0x3f80_0000, 0xbf80_0000, 0x7f80_0000, 0xff80_0000];
    let events: Vec<ParameterEvent> = (0..10u32).map(|p| ParameterEvent { offset: p, parameter: p, value: f32::from_bits(words[p as usize]) }).collect();
    let calls = vec![(64usize, events.clone()), (7, Vec::new()), (256, events.iter().map(|e| ParameterEvent { parameter: 9 - e.parameter, ..*e }).collect())];
    let name = format!("{}transport", tag(combos));
    let expected = run(&mut load(&build(&plan, Backend::Llvm, &name), 48000.0), &plan, &calls, 0x9fc0);
    for &options in combos {
        let actual = run(&mut load(&build(&plan, Backend::LlvmLanes(options), &name), 48000.0), &plan, &calls, 0x9fc0);
        assert_eq!(actual.1, expected.1, "{}: state words must be exact", options.name());
    }
}

#[test]
fn programs_only_lanes_can_build_match_tick_and_reference() {
    // A 600-state shift chain: llvm's block frame needs a stack probe (refused); llvm-lanes keeps the state in
    // registers and spills less. With no llvm block to compare, the same DLL's llvm tick and the evaluator are the oracle.
    let mut source = String::from("processor Chain {\n    input x: f32;\n    param g: f32 = 0.5;\n");
    for i in 0..600 { source.push_str(&format!("    state s{i}: f32 = 0.0;\n")); }
    source.push_str("    output y: f32;\n    process {\n        y = s599 * g + s0;\n        s0 <- x;\n");
    for i in 1..600 { source.push_str(&format!("        s{i} <- s{} * 0.999;\n", i - 1)); }
    source.push_str("    }\n}\n");
    let plan = compile(&source, None).unwrap();
    let refused = artifact::build(&plan, Backend::Llvm, &directory("chain600-llvm"), 3).err().unwrap();
    assert!(refused.contains("unsupported call"), "{refused}");
    let lanes = build(&plan, Backend::LlvmLanes(Options::ALL), "chain600");
    let mut rng = Rng(600);
    for s in 0..4 {
        let calls = scenario(&plan, &mut rng, 5, s % 2 == 1);
        let block = run(&mut load(&lanes, 48000.0), &plan, &calls, MODES[s]);
        let mut tick = load(&lanes, 48000.0);
        tick.set_execution_mode(musicalqcompiler::host::ExecutionMode::Tick);
        compare(&plan, &format!("chain600 scenario {s} tick"), &block, &run(&mut tick, &plan, &calls, MODES[s]));
        compare(&plan, &format!("chain600 scenario {s} reference"), &block, &reference(&plan, &calls, 48000.0));
    }
    // poly at 32 voices: llvm refuses it; llvm-lanes builds it, falling back to lighter options if it must, and says so.
    let plan = compile(&poly(32), None).unwrap();
    assert!(artifact::build(&plan, Backend::Llvm, &directory("poly32-llvm"), 3).err().unwrap().contains("unsupported call"));
    let lanes = build(&plan, Backend::LlvmLanes(Options::ALL), "poly32");
    let report = std::fs::read_to_string(lanes.dll.with_extension("lanes.txt")).unwrap();
    assert!(report.contains("32 voices in 8 vector(s)"), "{report}");
    eprintln!("poly32: {}", report.lines().next().unwrap());
    let mut rng = Rng(32);
    for s in 0..2 {
        let calls = scenario(&plan, &mut rng, 3, s == 1);
        let block = run(&mut load(&lanes, 48000.0), &plan, &calls, MODES[s]);
        let mut tick = load(&lanes, 48000.0);
        tick.set_execution_mode(musicalqcompiler::host::ExecutionMode::Tick);
        compare(&plan, &format!("poly32 scenario {s} tick"), &block, &run(&mut tick, &plan, &calls, MODES[s]));
        compare(&plan, &format!("poly32 scenario {s} reference"), &block, &reference(&plan, &calls, 48000.0));
    }
}

#[test]
fn reset_and_reprepare_keep_lanes_equal_to_llvm() {
    let plan = compile(&poly(8), None).unwrap();
    let widths: &[Options] = if std::arch::is_x86_feature_detected!("avx2") { &[Options::ALL, Options::WIDE] } else { &[Options::ALL] };
    for &options in widths {
        let (baseline, lanes) = (build(&plan, Backend::Llvm, "lifecycle"), build(&plan, Backend::LlvmLanes(options), "lifecycle"));
        let mut rng = Rng(99);
        let calls = scenario(&plan, &mut rng, 6, false);
        let (mut a, mut b) = (load(&baseline, 48000.0), load(&lanes, 48000.0));
        for step in 0..4 {
            let expected = run(&mut a, &plan, &calls, MODES[step]);
            let actual = run(&mut b, &plan, &calls, MODES[step]);
            compare(&plan, &format!("lifecycle step {step} {}", options.name()), &actual, &expected);
            match step { 0 => { a.reset(); b.reset(); } 1 => { a.reprepare(96000.0, 4096).unwrap(); b.reprepare(96000.0, 4096).unwrap(); } _ => {} }
        }
    }
}

#[test]
fn cli_builds_lanes_and_public_abi_takes_them_with_ssa_storage_only() {
    let plan = compile(&poly(8), None).unwrap();
    let directory = directory("cli");
    let artifact = artifact::build(&plan, Backend::parse("llvm-lanes").unwrap(), &directory, 3).unwrap();
    let report = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap();
    assert!(report.contains("lanes: fold of 8 voices") && report.contains("2 vector(s) of 4"), "{report}");
    let metadata = std::fs::read_to_string(artifact.dll.with_extension("metadata.json")).unwrap();
    assert!(metadata.contains("\"backend\": \"llvm-lanes\"") && metadata.contains("CL01"), "{metadata}");
    let disassembly = std::fs::read_to_string(artifact.dll.with_extension("disassembly.txt")).unwrap();
    assert!(disassembly.contains("mulps") && (disassembly.contains("cmpltps") || disassembly.contains("cmpleps")), "no packed arithmetic");
    let program = musicalqlang::compile(&poly(8), None).unwrap();
    // CL06: the public ABI takes llvm-lanes with SSA storage only, and SSE2 only (tests/lanes_public.rs runs the modules).
    let error = musicalqcompiler::public::build(&program, Backend::LlvmLanes(Options::ALL), &directory.join("public"), 3).err().unwrap();
    assert!(error.contains("requires --public-storage ssa"), "{error}");
    let error = musicalqcompiler::public::build_with_options(&program, Backend::LlvmLanes(Options::WIDE), &directory.join("public-wide"), 3, false,
        musicalqcompiler::public::Storage::Ssa).err().unwrap();
    assert!(error.contains("SSE2 only"), "{error}");
}

/// `voices` voices of a `states`-deep filter chain: state i mixes states i, i-1, ..., i-taps+1, each weighted by the
/// voice's note times its own literal. Every state is resident and every weight is a hoisted per-voice vector, so the
/// frame grows with states x taps (CL04's probe test).
fn bank(states: usize, taps: usize, voices: usize) -> String {
    let mut s = String::from("processor Bank {\n    note on: f32 = 0.0;\n    note k: f32 = 0.5;\n");
    for i in 0..states { s.push_str(&format!("    state s{i}: f32 = 0.0;\n")); }
    s.push_str(&format!("    output y: f32;\n    process {{\n        y = s{} * 0.25;\n        s0 <- s0 * k + on;\n", states - 1));
    for i in 1..states {
        let terms: Vec<String> = (0..taps.min(i + 1)).map(|j| format!("s{} * (k * {:.4})", i - j, 0.9 - (i * taps + j) as f64 * 0.0001)).collect();
        s.push_str(&format!("        s{i} <- {};\n", terms.join(" + ")));
    }
    s + &format!("    }}\n}}\n\nprocessor Group {{\n    voices v: Bank[{voices}];\n    output y: f32;\n    process {{\n        y = v();\n    }}\n}}\n")
}

/// MEMORY_BASIC_INFORMATION (x64).
#[repr(C)]
#[derive(Default)]
struct MemoryInfo { base: usize, allocation_base: usize, allocation_protect: u32, partition: u16, region: usize, state: u32, protect: u32, kind: u32 }

#[link(name = "kernel32")]
extern "system" {
    fn VirtualQuery(address: *const u8, info: *mut MemoryInfo, length: usize) -> usize;
    fn CreateThread(attributes: *const u8, stack: usize, start: extern "system" fn(*mut u8) -> u32, parameter: *mut u8, flags: u32, id: *mut u32) -> isize;
    fn WaitForSingleObject(handle: isize, milliseconds: u32) -> u32;
    fn CloseHandle(handle: isize) -> i32;
}

/// State and PAGE_GUARD bit of the page holding `address` (VirtualQuery reports from that page upward).
fn page(address: usize) -> (u32, bool) {
    let mut info = MemoryInfo::default();
    assert_ne!(unsafe { VirtualQuery(address as *const u8, &mut info, std::mem::size_of::<MemoryInfo>()) }, 0, "VirtualQuery failed");
    (info.state, info.protect & 0x100 != 0)
}

/// Below `here` on this thread's stack: committed bytes, then guard bytes, before reserved memory begins.
fn stack_below(here: usize) -> (usize, usize) {
    const COMMIT: u32 = 0x1000;
    let mut bottom = here & !4095;
    while page(bottom - 4096) == (COMMIT, false) { bottom -= 4096; }
    let mut guard = 0;
    while page(bottom - guard - 4096) == (COMMIT, true) { guard += 4096; }
    assert_eq!(page(bottom - guard - 4096).0, 0x2000, "reserved stack expected below the guard pages");
    (here - bottom, guard)
}

/// An instance moved to another thread; the test uses it there alone.
struct Sendable(Instance);
unsafe impl Send for Sendable {}

/// Runs `work` on a thread made by CreateThread with a 1 MiB reservation, the kind of thread a host processes audio
/// on: two committed pages and a three-page guard region on this machine, where Rust's own threads ask for six.
fn on_raw_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    type Job = Box<dyn FnOnce() + Send>;
    extern "system" fn start(parameter: *mut u8) -> u32 {
        let job = unsafe { Box::from_raw(parameter as *mut Job) };
        job();
        0
    }
    let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
    let out = slot.clone();
    let job: Job = Box::new(move || { *out.lock().unwrap() = Some(std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))); });
    let parameter = Box::into_raw(Box::new(job)) as *mut u8;
    // STACK_SIZE_PARAM_IS_A_RESERVATION: commit stays at the image default.
    let handle = unsafe { CreateThread(std::ptr::null(), 1 << 20, start, parameter, 0x10000, std::ptr::null_mut()) };
    assert_ne!(handle, 0, "CreateThread failed");
    unsafe { WaitForSingleObject(handle, u32::MAX); CloseHandle(handle); }
    let result = slot.lock().unwrap().take().expect("raw thread ended without a result");
    result.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Processes the probe test's stream on a fresh raw thread: first `tick`, the same module's per-sample path, whose host
/// calls commit whatever stack the host code itself uses; then the stack below this point is measured; then `block`,
/// the probed kernel. Returns the block result, the tick result, and the committed and guard bytes measured between.
fn on_fresh_stack(tick: Instance, block: Instance, plan: &Plan, calls: &[(usize, Vec<ParameterEvent>)])
    -> ((Vec<u32>, Vec<Vec<u32>>), (Vec<u32>, Vec<Vec<u32>>), usize, usize) {
    let (tick, block, plan, calls) = (Sendable(tick), Sendable(block), plan.clone(), calls.to_vec());
    on_raw_thread(move || {
        let (mut tick, mut block) = (tick, block);
        let expected = run(&mut tick.0, &plan, &calls, 0x9fc0);
        let marker = 0u8;
        let (committed, guard) = stack_below(std::hint::black_box(&marker) as *const u8 as usize);
        (run(&mut block.0, &plan, &calls, 0x9fc0), expected, committed, guard)
    })
}

const NEGATIVE_CONTROL: &str = "MUSICALQ_PROBE_NEGATIVE_CONTROL";

/// The probe test's negative control, run only as a child process (with NEGATIVE_CONTROL naming a DLL whose probe
/// reads were replaced by NOPs). Its kernel must die with an access violation; returning means the stack was deep
/// enough without the probe, and the exit code says so.
#[test]
fn probe_negative_control_child() {
    let Some(dll) = std::env::var_os(NEGATIVE_CONTROL) else { return };
    let plan = compile(&bank(256, 6, 2), None).unwrap();
    let calls = scenario(&plan, &mut Rng(4242), 3, false);
    let load_from = |path: &std::ffi::OsStr| unsafe { Instance::load(Path::new(path), &plan, 48000.0).unwrap() };
    let mut tick = load_from(&dll);
    tick.set_execution_mode(musicalqcompiler::host::ExecutionMode::Tick);
    let _ = on_fresh_stack(tick, load_from(&dll), &plan, &calls);
    std::process::exit(3);
}

/// CL03: a kernel whose frame passes one page carries an inline probe instead of a `__chkstk` call. It must run on a
/// stack that is still mostly uncommitted. Windows commits a thread's stack through a guard region below the committed
/// part; touching a page below that region faults. So the DLL is loaded on this thread, where the loader's deep stack
/// use cannot pre-commit the fresh thread's pages, and only the processing runs on a fresh raw thread. The test checks
/// its precondition, that the kernel reaches at least a page below the guard region, and runs a negative control: the
/// same DLL with its probe reads replaced by NOPs must fault in a child process.
fn fresh_stack_matches(artifact: &Artifact, plan: &Plan, name: &str) {
    let report = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap();
    assert!(report.starts_with("probe: "), "{name}: expected an inline probe: {report}");
    let depth: usize = report.lines().next().unwrap().split("stack depth ").nth(1).and_then(|t| t.trim_end_matches(')').parse().ok())
        .unwrap_or_else(|| panic!("{name}: no stack depth in {report}"));
    let listing = std::fs::read_to_string(artifact.dll.with_extension("disassembly.txt")).unwrap();
    assert!(!listing.contains("__chkstk") && listing.contains("test\tdword ptr [rsp - 0x2000], eax"), "{name}: probe reads missing");
    let calls = scenario(plan, &mut Rng(4242), 3, false);
    let mut tick = load(artifact, 48000.0);
    tick.set_execution_mode(musicalqcompiler::host::ExecutionMode::Tick);
    let (fresh, expected, committed, guard) = on_fresh_stack(tick, load(artifact, 48000.0), plan, &calls);
    eprintln!("{name}: kernel stack depth {depth}; the fresh thread had {committed} committed bytes and {guard} guard bytes below the caller");
    assert!(guard > 0 && depth >= committed + guard + 4096, "{name}: a {depth}-byte kernel must reach a page below {committed} committed and {guard} guard bytes, or this test proves nothing");
    compare(plan, &format!("{name} fresh thread against tick"), &fresh, &expected);
    compare(plan, &format!("{name} fresh thread against reference"), &fresh, &reference(plan, &calls, 48000.0));

    // Negative control: the probe reads, as encoded in the listing, replaced by 7-byte NOPs in a copy of the DLL.
    let reads: Vec<Vec<u8>> = listing.lines().skip_while(|l| !l.contains("<mq_process_v1>:")).skip(1).take_while(|l| l.contains("\ttest\tdword ptr [rsp - "))
        .map(|l| l.split('\t').nth(0).unwrap().split(':').nth(1).unwrap().split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()).collect();
    assert!(reads.len() >= 2 && reads.iter().all(|r| r.len() == 7), "{name}: probe reads not found in the listing");
    let probe: Vec<u8> = reads.concat();
    let mut bytes = std::fs::read(&artifact.dll).unwrap();
    let at: Vec<usize> = bytes.windows(probe.len()).enumerate().filter(|(_, w)| *w == probe.as_slice()).map(|(i, _)| i).collect();
    assert_eq!(at.len(), 1, "{name}: the probe bytes must occur once in the DLL");
    for chunk in bytes[at[0]..at[0] + probe.len()].chunks_mut(7) { chunk.copy_from_slice(&[0x0f, 0x1f, 0x80, 0, 0, 0, 0]); }
    let patched = artifact.dll.with_file_name(format!("negative-control-{}.dll", if name.contains("wide=true") { "wide" } else { "sse" }));
    std::fs::write(&patched, bytes).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["probe_negative_control_child", "--exact", "--nocapture", "--test-threads", "1"]).env(NEGATIVE_CONTROL, &patched)
        .output().unwrap();
    assert_eq!(child.status.code(), Some(0xC000_0005u32 as i32),
        "{name}: without its probe reads the kernel must fault on the fresh stack; the child exited {:?}\n{}", child.status, String::from_utf8_lossy(&child.stderr));
}

#[test]
fn inline_probes_replace_the_stack_probe_call_and_run_on_a_fresh_stack() {
    let plan = compile(&bank(256, 6, 2), None).unwrap();
    let mut widths = vec![Options::ALL];
    if avx2() { widths.push(Options::WIDE); }
    for options in widths {
        let artifact = build(&plan, Backend::LlvmLanes(options), "probe-bank");
        fresh_stack_matches(&artifact, &plan, &format!("bank 256 states x 6 taps, 2 voices, {}", options.name()));
    }
}

// CL03: eight voices per AVX2 vector (`Options::wide`). The same oracles as above: every output and state word
// after every call against llvm (or, where llvm refuses the program, the same DLL's llvm tick) and the evaluator.

/// True when this CPU runs AVX2; the wide tests pass vacuously, and say so, where it does not.
fn avx2() -> bool {
    let present = std::arch::is_x86_feature_detected!("avx2");
    if !present { eprintln!("CL03 wide tests skipped: this CPU has no AVX2"); }
    present
}

fn widen(combos: &[Options]) -> Vec<Options> { combos.iter().map(|o| Options { wide: true, ..*o }).collect() }

#[test]
fn wide_poly_packs_eight_voices_per_vector_at_every_count_and_matches_llvm() {
    if !avx2() { return; }
    for (count, vectors) in [(2, 1), (3, 1), (5, 1), (7, 1), (8, 1), (9, 1), (10, 2), (12, 2), (16, 2)] {
        let combos = widen(if count == 8 || count == 12 { &COMBOS } else { &MAIN });
        let plan = check(&poly(count), &format!("poly{count}"), if count == 8 { 8 } else { 3 }, count as u64, &combos);
        let lane = lanes::plan(&plan, Options::WIDE).unwrap();
        assert_eq!(lane.vectors, vectors, "wide poly{count}: {}", lane.dump());
        let packed = lane.place.iter().filter(|p| **p != Place::Scalar).count();
        let packed_voices = if count % 8 == 1 { count - 1 } else { count };
        assert_eq!(packed, packed_voices * 254, "wide poly{count} packed values");
        assert_eq!(lane.states.len(), vectors * 8, "wide poly{count} lane states");
        assert!(lane.classes.iter().all(|c| c.members.len() == 8), "wide poly{count}: class width");
    }
    let artifact = build(&compile(&poly(16), None).unwrap(), Backend::LlvmLanes(Options::WIDE), "poly16");
    let disassembly = std::fs::read_to_string(artifact.dll.with_extension("disassembly.txt")).unwrap();
    let function = |name: &str| disassembly.lines().skip_while(|l| !l.contains(&format!("<{name}>:"))).skip(1)
        .take_while(|l| !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
    let (process, tick) = (function("mq_process_v1"), function("mq_tick_v1"));
    assert!(process.contains("vmulps\tymm") && process.contains("vzeroupper"), "the wide kernel should use 256-bit AVX");
    assert!(tick.contains("mulss") && !tick.contains("ymm") && !tick.contains("vmov"), "the tick function must stay SSE2");
    let metadata = std::fs::read_to_string(artifact.dll.with_extension("metadata.json")).unwrap();
    assert!(metadata.contains("\"features\": \"SSE2; mq_process_v1 AVX2\""), "{metadata}");
    let report = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap();
    assert!(report.contains("16 voices in 2 vector(s) of 8"), "{report}");
}

#[test]
fn wide_corpus_generated_and_hand_written_programs_match_llvm_and_reference() {
    if !avx2() { return; }
    let corpus = [
        ("gain", include_str!("../examples/gain.aud")), ("recurrence", include_str!("../examples/recurrence.aud")),
        ("conditional", include_str!("../examples/conditional.aud")), ("integer_pulse", include_str!("../examples/integer_pulse.aud")),
        ("pressure", include_str!("../examples/pressure.aud")), ("math_voice", include_str!("../examples/math_voice.aud")),
        ("bell", include_str!("fixtures/lanes/bell.aud")), ("drive", include_str!("fixtures/lanes/drive.aud")),
        ("svf", include_str!("fixtures/lanes/svf.aud")), ("composed", include_str!("fixtures/lanes/composed.aud")),
    ];
    for (k, (name, source)) in corpus.iter().enumerate() {
        let plan = check(source, name, 6, 2000 + k as u64, &widen(&MAIN));
        if *name == "math_voice" { assert_eq!(lanes::plan(&plan, Options::WIDE).unwrap().vectors, 1); }
    }
    generated(&widen(&MAIN));
    let twins = "processor Osc { param f: f32 = 440.0; state p: f32 = 0.0; output y: f32; process { y = sin2pi(p); let n = p + f / sample_rate; p <- select(n >= 1.0, n - 1.0, n); } }\n\
        processor Twins { node a: Osc; node b: Osc; output y: f32; process { y = 0.0 + a() + b(); } }";
    let plan = check(twins, "twins", 4, 77, &widen(&COMBOS));
    assert_eq!(lanes::plan(&plan, Options::WIDE).unwrap().vectors, 1);
    parent_reads_at(&[(2, 1), (5, 1), (6, 1), (9, 1), (10, 2)], &widen(&COMBOS));
    transport(&widen(&COMBOS));
}

#[test]
fn wide_vector_comparisons_and_rest_skipping_match() {
    if !avx2() { return; }
    // The comparison matrix at 7 voices (one vector, one padding lane) and 12 (one full vector and one half).
    for (count, vectors, combos) in [(7usize, 1usize, widen(&COMBOS)), (12, 2, widen(&MAIN))] {
        let source = format!("processor Compare {{\n    note a: f32 = 0.0;\n    note b: f32 = 0.0;\n    state s: f32 = 1.0;\n    state t: f32 = 0.0;\n    output y: f32;\n\
            process {{\n        let w = select(a <= b, 1.0, 0.0) + select(a < b, 2.0, 0.0) + select(a >= b, 4.0, 0.0) + select(a > b, 8.0, 0.0) + select(a == b, 16.0, 0.0) + select(a != b, 32.0, 0.0);\n\
            let v = select(s <= a, 64.0, 0.0) + select(s < b, 128.0, 0.0) + select(t >= s, 256.0, 0.0) + select(t > a, 512.0, 0.0) + select(t == b, 1024.0, 0.0) + select(s != t, 2048.0, 0.0);\n\
            y = w + v;\n        s <- select(t <= s, b, a);\n        t <- t + 0.5;\n    }}\n}}\n\
            processor Matrix {{ voices v: Compare[{count}]; output y: f32; process {{ y = v(); }} }}");
        let plan = check(&source, &format!("compare-matrix{count}"), 24, 80 + count as u64, &combos);
        assert_eq!(lanes::plan(&plan, Options::WIDE).unwrap().vectors, vectors);
    }
    // Rest skipping: a vector skips only when all of its (up to eight) real voices rest.
    rest_skipping(&[8, 6, 9, 16, 12], &widen(&MAIN));
}

/// heavy.aud with `count` voices: a subtractive voice of commercial weight that llvm's block cannot build.
fn heavy(count: usize) -> String {
    include_str!("fixtures/lanes/heavy.aud").replace("voices v: Voice[8];", &format!("voices v: Voice[{count}];"))
}

#[test]
fn heavy_voices_match_tick_and_reference_at_both_widths() {
    // llvm refuses heavy.aud even at 4 voices (its block frame needs a stack probe), so the same DLL's llvm
    // tick and the evaluator are the oracle, at both widths.
    let mut widths = vec![Options::ALL];
    if avx2() { widths.push(Options::WIDE); }
    for count in [6usize, 12] {
        let plan = compile(&heavy(count), None).unwrap();
        if count == 6 { assert!(artifact::build(&plan, Backend::Llvm, &directory("heavy6-llvm"), 3).err().unwrap().contains("unsupported call")); }
        for &options in &widths {
            let lanes = build(&plan, Backend::LlvmLanes(options), &format!("heavy{count}"));
            let report = std::fs::read_to_string(lanes.dll.with_extension("lanes.txt")).unwrap();
            // Every build keeps every option: a frame past one page gets an inline probe (CL03), never lighter options.
            // Whether heavy12 wide needs one depends on the frame, which CL04's guards change (4,120 bytes before them).
            let first = report.lines().next().unwrap_or("");
            assert!(!first.starts_with("fallback"), "heavy{count} {}: {report}", options.name());
            if first.starts_with("probe") { assert!(first.contains(&format!("built with {} probe_depth=", options.name())), "{report}"); }
            assert_eq!(lanes::plan(&plan, options).unwrap().vectors, count.div_ceil(options.width()), "{report}");
            let mut rng = Rng(400 + count as u64);
            for s in 0..4 {
                let calls = scenario(&plan, &mut rng, 4, s % 2 == 1);
                let rate = [44100.0, 48000.0, 96000.0, 8000.0][s];
                let block = run(&mut load(&lanes, rate), &plan, &calls, MODES[s]);
                let mut tick = load(&lanes, rate);
                tick.set_execution_mode(musicalqcompiler::host::ExecutionMode::Tick);
                let label = format!("heavy{count} scenario {s} {}", options.name());
                compare(&plan, &format!("{label} tick"), &block, &run(&mut tick, &plan, &calls, MODES[s]));
                compare(&plan, &format!("{label} reference"), &block, &reference(&plan, &calls, rate));
            }
        }
    }
}

// CL04: work that only the true arm of a select holding a state needs (a `when` block, D024) runs only on frames
// whose condition is true. Same oracles: every output and state word after every call.

/// The guard variants a block program runs under: CL04 as built, blocks off, every legal guard however small, and
/// every legal guard on any select (the experimental `selects`).
const GUARDS: [Options; 4] = [Options::ALL, Options { blocks: false, ..Options::ALL }, Options { guard_min: 1, ..Options::ALL },
    Options { guard_min: 1, selects: true, ..Options::ALL }];

/// Like `check_plan`, with the first build's own llvm tick path and the evaluator as the oracle, for programs whose
/// size llvm's block refuses.
fn check_tick(plan: Plan, name: &str, scenarios: usize, seed: u64, combos: &[Options]) -> Plan {
    let name = &format!("{}{name}", tag(combos));
    let builds: Vec<(Options, Artifact)> = combos.iter().map(|o| (*o, build(&plan, Backend::LlvmLanes(*o), name))).collect();
    let mut rng = Rng(seed | 1);
    for s in 0..scenarios {
        let count = 3 + rng.below(4);
        let calls = scenario(&plan, &mut rng, count, s % 2 == 1);
        let rate = [8000.0, 44100.0, 48000.0, 96000.0, 192000.0][s % 5];
        let mode = MODES[s % MODES.len()];
        let mut tick = load(&builds[0].1, rate);
        tick.set_execution_mode(musicalqcompiler::host::ExecutionMode::Tick);
        let expected = run(&mut tick, &plan, &calls, mode);
        compare(&plan, &format!("{name} scenario {s} reference"), &reference(&plan, &calls, rate), &expected);
        for (options, artifact) in &builds {
            compare(&plan, &format!("{name} scenario {s} {}", options.name()), &run(&mut load(artifact, rate), &plan, &calls, mode), &expected);
        }
    }
    plan
}

/// pad.aud with `voices` voices.
fn pad(voices: usize) -> String {
    include_str!("fixtures/lanes/pad.aud").replace("voices v: Voice[8];", &format!("voices v: Voice[{voices}];"))
}

/// pad.aud with each voice's `due` (its compare of the parent's tick) replaced by the parent's own `due`, so the
/// condition reaches the lanes as one broadcast scalar, as D024's `every(N)` does. The compares are left dead.
fn pad_uniform(voices: usize) -> Plan {
    let mut plan = compile(&pad(voices), None).unwrap();
    // The parent's tick: `select(clock == 0, 1.0, 0.0)`, the only select of literal 1.0 and 0.0 on a state compared with 0.
    let constant = |v: usize, x: f32| matches!(plan.values[v].instruction, Instruction::Constant(bits) if bits == x.to_bits());
    let ticks: Vec<usize> = (0..plan.values.len()).filter(|i| match plan.values[*i].instruction {
        Instruction::Select(c, a, b) => constant(a, 1.0) && constant(b, 0.0) && matches!(plan.values[c].instruction,
            Instruction::IntCompare(Comparison::Eq, s, z) if matches!(plan.values[s].instruction, Instruction::State(_)) && matches!(plan.values[z].instruction, Instruction::IntConstant(0))),
        _ => false,
    }).collect();
    assert_eq!(ticks.len(), 1, "one parent tick");
    let Instruction::Select(due, ..) = plan.values[ticks[0]].instruction else { unreachable!() };
    let compares: Vec<usize> = (0..plan.values.len())
        .filter(|i| matches!(plan.values[*i].instruction, Instruction::Compare(Comparison::Gt, t, _) if t == ticks[0])).collect();
    assert_eq!(compares.len(), voices, "one tick compare per voice");
    for value in &mut plan.values {
        if let Instruction::Select(c, ..) = &mut value.instruction { if compares.contains(c) { *c = due; } }
    }
    plan.verify().unwrap();
    plan
}

#[test]
fn control_blocks_run_only_on_their_frames_and_match_llvm_and_reference() {
    // An effect whose LFO and coefficients update every 32 frames: one scalar condition, one guard in the frame body.
    let wah = check(include_str!("fixtures/lanes/wah.aud"), "wah", 12, 600, &GUARDS);
    let lane = lanes::plan(&wah, Options::ALL).unwrap();
    assert_eq!(lane.guards.len(), 1, "{}", lane.dump());
    assert!(matches!(lane.guards[0].cond, Cond::Scalar(_)) && lane.guards[0].parent == Region::Top && lane.guards[0].items.len() >= 100, "{}", lane.dump());
    assert!(lanes::plan(&wah, Options { blocks: false, ..Options::ALL }).unwrap().guards.is_empty());
    // A pad whose voices update their LFO and filter every 16 frames: a per-voice condition, its guard inside each
    // vector's rest skip.
    for (voices, vectors) in [(3, 1), (4, 1), (6, 2), (8, 2)] {
        let combos: &[Options] = if voices == 8 { &GUARDS } else { &GUARDS[..2] };
        let plan = check_tick(compile(&pad(voices), None).unwrap(), &format!("pad{voices}"), 6, 610 + voices as u64, combos);
        let lane = lanes::plan(&plan, Options::ALL).unwrap();
        assert_eq!((lane.vectors, lane.skips.len(), lane.guards.len()), (vectors, vectors, vectors), "{}", lane.dump());
        for guard in &lane.guards {
            assert!(matches!((guard.cond, guard.parent), (Cond::Class(_), Region::Rest(_))) && guard.items.len() >= 100, "{}", lane.dump());
        }
    }
    // The condition broadcast from the parent: one scalar condition, split into a guard per vector's rest skip.
    let plan = check_tick(pad_uniform(8), "pad8-uniform", 6, 620, &GUARDS);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert!(lane.guards.len() == 2 && lane.guards.iter().all(|g| matches!((g.cond, g.parent), (Cond::Scalar(_), Region::Rest(_)))), "{}", lane.dump());
    // Nested blocks: `when outer { a <- ...; when inner { b <- ...; count <- ... } }`.
    let nest = "processor Nest {\n    input x: f32;\n    param p: f32 = 0.5;\n    state clock: i32 = 0;\n    state count: i32 = 0;\n    state a: f32 = 0.0;\n    state b: f32 = 0.0;\n    output y: f32;\n\
        process {\n        let outer = clock == 0;\n        clock <- select(outer, 7, clock - 1);\n        let inner = x > 0.0;\n\
        let heavy = tanh(x * p) + exp2(x * 0.5) + sin2pi(x * 0.25);\n        a <- select(outer, heavy + a * 0.5, a);\n\
        b <- select(outer, select(inner, heavy * 2.0 - b + tanh(b), b), b);\n        count <- select(outer, select(inner, count + 1, count), count);\n\
        y = a + b + to_f32(count);\n    }\n}\n";
    let plan = check(nest, "nest", 12, 630, &GUARDS);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert!(lane.guards.len() == 2 && lane.guards.iter().any(|g| matches!(g.parent, Region::Guard(_))), "nested guards expected: {}", lane.dump());
    // The language session's counterexample: `k` feeds the output too, so nothing may be skipped.
    let share = "processor Share {\n    input x: f32;\n    state clock: i32 = 0;\n    state g: f32 = 0.0;\n    output y: f32;\n\
        process {\n        let due = clock == 0;\n        clock <- select(due, 15, clock - 1);\n        let k = tanh(x * 3.0) + exp2(x);\n\
        g <- select(due, k, g);\n        y = k + g;\n    }\n}\n";
    let plan = check(share, "share", 8, 640, &GUARDS[..3]);
    for options in &GUARDS[..3] { assert!(lanes::plan(&plan, *options).unwrap().guards.is_empty(), "share {}", options.name()); }
    // A select used both by a commit and by work on the same condition: one guard would have to run both before and
    // after it, so the planner drops it and the program runs unguarded.
    let cycle = "processor Cycle {\n    input x: f32;\n    state clock: i32 = 0;\n    state g: f32 = 0.0;\n    state h: f32 = 0.0;\n    output y: f32;\n\
        process {\n        let due = clock == 0;\n        clock <- select(due, 3, clock - 1);\n        let s = select(due, tanh(x * 3.0) + exp2(x), g);\n\
        g <- s;\n        h <- select(due, tanh(s * 2.0) + exp2(s), h);\n        y = g + h;\n    }\n}\n";
    let plan = check(cycle, "cycle", 8, 650, &GUARDS[..3]);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert!(lane.guards.is_empty() && lane.remarks.iter().any(|r| r.contains("1 guards on a cycle")), "{}", lane.dump());
    // poly.aud's envelope holds its attack and release starts on note events: guarded without any block.
    let lane = lanes::plan(&compile(&poly(8), None).unwrap(), Options::ALL).unwrap();
    assert!(lane.guards.len() == 4 && lane.guards.iter().all(|g| matches!((g.cond, g.parent), (Cond::Class(_), Region::Rest(_)))), "{}", lane.dump());
}

/// hold.aud with `voices` voices, its trigger computed after the voice call (`late`) or before it.
fn hold(voices: usize, late: bool) -> String {
    let text = include_str!("fixtures/lanes/hold.aud").replace("voices v: Voice[4];", &format!("voices v: Voice[{voices}];"));
    if late { text } else { text.replace("        let mix = v();\n        let trigger = x > 0.0;\n", "        let trigger = x > 0.0;\n        let mix = v();\n") }
}

/// True when some guard lies in a vector's rest skip and some guard on the same scalar condition lies in the frame body.
fn split_guard(lane: &lanes::LanePlan) -> bool {
    lane.guards.iter().any(|g| matches!((g.cond, g.parent), (Cond::Scalar(_), Region::Rest(_))))
        && lane.guards.iter().any(|g| matches!((g.cond, g.parent), (Cond::Scalar(_), Region::Top)))
}

#[test]
fn held_mixes_and_outputs_match_llvm_and_reference() {
    // CL04 review, B1: a parent holds the voice mix on a condition the Plan computes after the voice call. The guard
    // inside the voices' rest skip branches on that condition, so the skip must be scheduled after it. Before the fix
    // LLVM refused the module ("Instruction does not dominate all uses!") and nothing fell back.
    for voices in [3usize, 6] {
        let plan = check(&hold(voices, true), &format!("hold-late{voices}"), 6, 700 + voices as u64, &GUARDS);
        let lane = lanes::plan(&plan, Options::ALL).unwrap();
        assert!(split_guard(&lane), "hold-late{voices}: {}", lane.dump());
    }
    // The same hold with the trigger first: guarded voice outputs, one condition's guards split between the frame body
    // and a rest skip, and guarded values merged as zeros on a resting vector.
    let plan = check(&hold(6, false), "hold-early6", 6, 710, &GUARDS);
    assert!(split_guard(&lanes::plan(&plan, Options::ALL).unwrap()), "hold-early6");
    // D024's `when every(4) { held <- mix; }` lowered by hand, the clock compared after the voice call.
    let plan = check(include_str!("fixtures/lanes/decimate.aud"), "decimate", 6, 720, &GUARDS);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert!(split_guard(&lane), "decimate: {}", lane.dump());
    // CL04 review, M1: the output is a use. `k` is held on the clock and is also the output, so it runs every frame.
    let output_arm = "processor OutputArm {\n    input x: f32;\n    state clock: i32 = 0;\n    state g: f32 = 0.0;\n    output y: f32;\n\
        process {\n        let due = clock == 0;\n        clock <- select(due, 15, clock - 1);\n\
        let k = tanh(x * 3.0) + exp2(x) * sin2pi(x * 0.25);\n        g <- select(due, k, g);\n        y = k;\n    }\n}\n";
    // (With `selects`, the selects inside the inlined `tanh` and `sin2pi` may still be guarded; the outputs are checked.)
    let plan = check(output_arm, "output-arm", 8, 730, &GUARDS);
    for options in &GUARDS[..3] { assert!(lanes::plan(&plan, *options).unwrap().guards.is_empty(), "output-arm {}", options.name()); }
    // A voice whose output is also held on its note event: the parent's fold reads the output every frame, so the
    // held value's work is never guarded, though the hold is a guard source.
    let held_output = "processor Voice {\n    note on: f32 = 0.0;\n    note pitch: f32 = 220.0;\n    state phase: f32 = 0.0;\n\
        state heard: f32 = 0.0;\n    state held: f32 = 0.0;\n    output y: f32;\n    rest when on == 0.0 && held == 0.0;\n\
        process {\n        let dt = pitch / sample_rate;\n        let started = on != heard;\n        heard <- on;\n\
        let k = sin2pi(phase) * on + tanh(phase * 2.0) * 0.5 + exp2(phase);\n        held <- select(started, k, held);\n        y = k;\n\
        phase <- select(phase + dt >= 1.0, phase + dt - 1.0, phase + dt);\n    }\n}\n\n\
        processor Group {\n    voices v: Voice[3];\n    output y: f32;\n    process {\n        y = v();\n    }\n}\n";
    let plan = check(held_output, "held-output", 6, 740, &GUARDS);
    for options in &GUARDS[..3] { assert!(lanes::plan(&plan, *options).unwrap().guards.is_empty(), "held-output {}", options.name()); }
}

#[test]
fn clamp_selects_keep_subnormal_bits_in_every_backend() {
    // The language session found that LLVM at -O3 can turn `select(x < a, a, x)` into minss/maxss, which under DAZ
    // return a subnormal x as zero; a select must copy its arm's bits. Subnormal parameters and notes reach clamp
    // selects at parameter rate, per frame through a state, and per voice in packed lanes; outputs and states are
    // compared word for word with llvm and the evaluator, which copies the arm.
    let source = "processor Voice {\n    note n: f32 = 0.0;\n    state held: f32 = 0.0;\n    output y: f32;\n    process {\n\
        held <- select(n < -2.0, -2.0, select(n > 3.0, 3.0, n));\n        y = held;\n    }\n}\n\n\
        processor Clamp {\n    param p: f32 = 0.0;\n    state t: f32 = 0.0;\n    state u: f32 = 0.0;\n    state w: f32 = 0.0;\n    voices v: Voice[6];\n    output y: f32;\n\
        process {\n        let mix = v();\n        let c = select(p < -2.0, -2.0, select(p > 3.0, 3.0, p));\n        t <- p;\n\
        u <- select(t < -2.0, -2.0, select(t > 3.0, 3.0, t));\n        w <- select(t > -2.0, select(t < 3.0, t, 3.0), -2.0);\n\
        y = select(mix != 0.0, mix, select(u != 0.0, u, c));\n    }\n}\n";
    let plan = compile(source, None).unwrap();
    let parameters = plan.parameter_initial.len() as u32;
    let words = [0x0000_0001u32, 0x8000_0001, 0x007f_ffff, 0x807f_ffff, 0x0040_0000, 0x3fc0_0000, 0xc040_0000, 0x4080_0000, 0x8000_0000];
    let calls: Vec<(usize, Vec<ParameterEvent>)> = (0..words.len()).map(|k| {
        // Every parameter (the parent's p and each voice's note) gets a rotation of the words, at frame 0 and frame 3.
        let mut events: Vec<ParameterEvent> = (0..parameters).flat_map(|q| [0u32, 3].map(|offset| ParameterEvent { offset, parameter: q,
            value: f32::from_bits(words[(k + q as usize + offset as usize) % words.len()]) })).collect();
        events.sort_by_key(|e| e.offset);
        (6, events)
    }).collect();
    let mut combos = vec![Options::ALL];
    if avx2() { combos.push(Options::WIDE); }
    let baseline = build(&plan, Backend::Llvm, "clamp-subnormal");
    let builds: Vec<(Options, Artifact)> = combos.iter().map(|o| (*o, build(&plan, Backend::LlvmLanes(*o), "clamp-subnormal"))).collect();
    let expected = reference(&plan, &calls, 48000.0);
    for mode in [0x1f80, 0x9fc0] {
        compare(&plan, &format!("clamp-subnormal llvm mode {mode:04x}"), &run(&mut load(&baseline, 48000.0), &plan, &calls, mode), &expected);
        for (options, lanes) in &builds {
            compare(&plan, &format!("clamp-subnormal {} mode {mode:04x}", options.name()), &run(&mut load(lanes, 48000.0), &plan, &calls, mode), &expected);
        }
    }
    // The subnormals did reach the states: the evaluator's last state holds one of them.
    assert!(expected.1.iter().flatten().any(|w| w & 0x7f80_0000 == 0 && w & 0x007f_ffff != 0), "no subnormal reached a state");
}

#[test]
fn generated_programs_match_with_every_legal_guard() {
    // Every select a guard source and no size floor: as many guards, nestings, drops and rest-skip splits as the
    // generated programs allow, at both widths where the CPU has AVX2.
    let forced = Options { guard_min: 1, selects: true, ..Options::ALL };
    let combos = if avx2() { vec![forced, Options { wide: true, ..forced }] } else { vec![forced] };
    generated(&combos);
}

#[test]
fn wide_control_blocks_match() {
    if !avx2() { return; }
    check(include_str!("fixtures/lanes/wah.aud"), "wah", 6, 660, &widen(&GUARDS));
    for voices in [6usize, 8, 12] { check_tick(compile(&pad(voices), None).unwrap(), &format!("pad{voices}"), 4, 670 + voices as u64, &widen(&GUARDS[..2])); }
    let plan = check_tick(pad_uniform(12), "pad12-uniform", 4, 690, &widen(&GUARDS));
    let lane = lanes::plan(&plan, Options::WIDE).unwrap();
    assert!(lane.guards.len() == 2 && lane.guards.iter().all(|g| matches!(g.cond, Cond::Scalar(_))), "{}", lane.dump());
    // B1's hold at 9 voices: a full vector of 8 and a lone ninth voice, each with its rest skip and guard (llvm's block
    // refuses 9 of these voices, so the oracle is the module's tick and the evaluator).
    let plan = check_tick(compile(&hold(9, true), None).unwrap(), "hold-late9", 4, 695, &widen(&GUARDS));
    assert!(split_guard(&lanes::plan(&plan, Options::WIDE).unwrap()), "hold-late9 wide");
}

// CL05: the language's own synths, compiled from source at the T001 frontend (019c8ce). A voice group may hand each
// voice its own parent value (D021): the planner proves the voices from the fold's +0.0 start up and reads those
// values as one scalar per lane, gathered. Same oracles: every output and state word after every call.

/// `check_plan` where llvm's block builds the program, else `check_tick`.
fn check_either(plan: Plan, name: &str, scenarios: usize, seed: u64, combos: &[Options]) -> Plan {
    match artifact::build(&plan, Backend::Llvm, &directory(&format!("{}{name}-probe", tag(combos))), 3) {
        Ok(_) => check_plan(plan, name, scenarios, seed, combos),
        Err(error) => { eprintln!("{name}: llvm baseline refused ({error}); checked against the tick path"); check_tick(plan, name, scenarios, seed, combos) }
    }
}

/// sweep.aud, the language's D024 pad (a chord sequencer, per-voice pitches and LFO rates, two `when` blocks, a rest
/// clause on the sequencer's note counters), with `voices` voices; its two per-voice lists extended in kind.
fn sweep(voices: usize) -> String {
    let shapes = ["low - 12.0", "mid", "high", "low", "mid + 12.0", "high - 12.0", "low + 12.0", "mid - 12.0"];
    let pitch: Vec<&str> = (0..voices).map(|k| shapes[k % shapes.len()]).collect();
    let rates: Vec<String> = (0..voices).map(|k| format!("{:.2}", 0.21 + 0.06 * k as f32)).collect();
    let text = include_str!("fixtures/lanes/sweep.aud");
    let call = "pitch: [low - 12.0, mid, high], cutoff: cutoff, resonance: resonance, sweep: [0.21, 0.27, 0.33]";
    assert!(text.contains(call) && text.contains("voices v: Voice[3];"));
    text.replace("voices v: Voice[3];", &format!("voices v: Voice[{voices}];")).replace(call,
        &format!("pitch: [{}], cutoff: cutoff, resonance: resonance, sweep: [{}]", pitch.join(", "), rates.join(", ")))
}

/// Typed random D021 programs: a voice with inputs, some handed one parent expression per voice, of unlike shapes,
/// and a rest clause that may read them.
fn lists_program(seed: u64) -> String {
    let mut g = Generator { rng: Rng(seed * 0xd1b5_4a32_d192_ed03 | 1), f32s: Vec::new(), i32s: Vec::new(), bools: Vec::new() };
    let voices = [2, 3, 4, 5, 6, 8, 9, 12][g.rng.below(8)];
    let input = g.rng.chance(40);
    let arguments = 1 + g.rng.below(3);
    let gate = g.rng.chance(50);
    let mut text = String::from("processor Voice {\n");
    for i in 0..arguments { text.push_str(&format!("    input a{i}: f32;\n")); g.f32s.push(format!("a{i}")); }
    if gate { text.push_str("    input gate: bool;\n"); g.bools.push("gate".into()); }
    if g.rng.chance(50) { text.push_str(&format!("    note n0: f32 = {};\n", g.initializer())); g.f32s.push("n0".into()); }
    let mut states = Vec::new();
    for i in 0..1 + g.rng.below(4) {
        let ty = ["f32", "f32", "i32", "bool"][g.rng.below(4)];
        let initial = match ty { "f32" => g.initializer(), "i32" => format!("{}", g.rng.below(9)), _ => "false".into() };
        text.push_str(&format!("    state s{i}: {ty} = {initial};\n"));
        match ty { "f32" => g.f32s.push(format!("s{i}")), "i32" => g.i32s.push(format!("s{i}")), _ => g.bools.push(format!("s{i}")) }
        states.push((format!("s{i}"), ty));
    }
    text.push_str("    output y: f32;\n");
    if g.rng.chance(70) { let rest = g.boolean(2); text.push_str(&format!("    rest when {rest};\n")); }
    text.push_str("    process {\n");
    for i in 0..g.rng.below(4) {
        let (kind, expression) = match g.rng.below(4) { 0 => ("i", g.i32(3)), 1 => ("b", g.boolean(3)), _ => ("f", g.f32(3)) };
        text.push_str(&format!("        let l{i} = {expression};\n"));
        match kind { "i" => g.i32s.push(format!("l{i}")), "b" => g.bools.push(format!("l{i}")), _ => g.f32s.push(format!("l{i}")) }
    }
    let output = g.f32(3);
    text.push_str(&format!("        y = {output};\n"));
    for (name, ty) in &states {
        if g.rng.chance(85) {
            let value = match *ty { "f32" => g.f32(3), "i32" => g.i32(3), _ => g.boolean(3) };
            text.push_str(&format!("        {name} <- {value};\n"));
        }
    }
    text.push_str("    }\n}\n\nprocessor Group {\n");
    if input { text.push_str("    input x: f32;\n"); }
    text.push_str(&format!("    param level: f32 = 0.75;\n    param depth: f32 = 0.25;\n    state memory: f32 = 0.0;\n    state count: i32 = 0;\n    voices v: Voice[{voices}];\n    output y: f32;\n    process {{\n"));
    // The parent's expressions read the parent's own names; a list gives each voice a different one.
    let mut p = Generator { rng: Rng(g.rng.next() as u64 | 1), f32s: vec!["level".into(), "depth".into(), "memory".into()],
        i32s: vec!["count".into()], bools: Vec::new() };
    if input { p.f32s.push("x".into()); }
    let mut given = Vec::new();
    for i in 0..arguments {
        let value = if p.rng.chance(75) { format!("[{}]", (0..voices).map(|_| p.f32(2)).collect::<Vec<_>>().join(", ")) } else { p.f32(2) };
        given.push(format!("a{i}: {value}"));
    }
    if gate {
        let value = if p.rng.chance(75) { format!("[{}]", (0..voices).map(|_| p.boolean(2)).collect::<Vec<_>>().join(", ")) } else { p.boolean(2) };
        given.push(format!("gate: {value}"));
    }
    text.push_str(&format!("        let mix = v({});\n        y = mix * level + memory;\n        memory <- mix * 0.25;\n        count <- count + 1;\n    }}\n}}\n", given.join(", ")));
    text
}

#[test]
fn language_synths_pack_with_gathered_arguments_and_match() {
    // sweep.aud at 3 voices as written, then wider: one vector per four voices, each with its rest skip, its `when`
    // blocks guarded inside the skip, and the pitches and LFO rates gathered per lane. (A lone last voice, the fifth
    // of five, stays scalar; its blocks are guarded in the frame body.)
    for (voices, vectors) in [(3usize, 1usize), (5, 1), (8, 2), (16, 4)] {
        let combos: &[Options] = if voices == 3 { &GUARDS } else { &GUARDS[..2] };
        let plan = check_either(compile(&sweep(voices), None).unwrap(), &format!("sweep{voices}"), if voices == 3 { 8 } else { 3 },
            800 + voices as u64, combos);
        let lane = lanes::plan(&plan, Options::ALL).unwrap();
        assert_eq!((lane.vectors, lane.skips.len()), (vectors, vectors), "sweep{voices}: {}", lane.dump());
        assert_eq!(lane.gathers.len(), 2 * vectors, "sweep{voices}: pitch and rate per vector: {}", lane.dump());
        assert!(lane.guards.iter().filter(|g| matches!(g.parent, Region::Rest(_))).count() >= vectors, "sweep{voices}: {}", lane.dump());
    }
    // synth.aud: per-voice pitches and cutoffs, the same rest clause, no blocks.
    let plan = check_either(compile(include_str!("fixtures/lanes/synth.aud"), None).unwrap(), "synth", 8, 820, &GUARDS[..2]);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert!(lane.vectors == 1 && lane.gathers.len() == 2, "synth: {}", lane.dump());
}

#[test]
fn wide_language_synths_match() {
    if !avx2() { return; }
    // Eight voices per AVX2 vector: one full vector for sweep8, two for sweep16, and synth's three voices in one.
    for (voices, vectors) in [(8usize, 1usize), (16, 2)] {
        let plan = check_tick(compile(&sweep(voices), None).unwrap(), &format!("sweep{voices}"), 3, 840 + voices as u64, &widen(&GUARDS[..2]));
        let lane = lanes::plan(&plan, Options::WIDE).unwrap();
        assert_eq!((lane.vectors, lane.skips.len(), lane.gathers.len()), (vectors, vectors, 2 * vectors), "wide sweep{voices}: {}", lane.dump());
    }
    check_either(compile(include_str!("fixtures/lanes/synth.aud"), None).unwrap(), "synth", 4, 860, &widen(&GUARDS[..2]));
}

#[test]
fn generated_per_voice_arguments_match_llvm_and_reference() {
    // MAIN, every select a guard source with no size floor (so gathered conditions meet guards too), and eight
    // lanes per vector where the CPU has AVX2.
    let mut combos = vec![MAIN[0], MAIN[1], MAIN[2], Options { guard_min: 1, selects: true, ..Options::ALL }];
    if avx2() { combos.push(Options::WIDE); }
    // Planted-fault runs may take fewer programs (MUSICALQ_LISTS_SEEDS); acceptance runs take all 120.
    let seeds: u64 = std::env::var("MUSICALQ_LISTS_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(120);
    let (mut compiled, mut gathered, mut failures) = (0, 0, Vec::new());
    for seed in 1..=seeds {
        let source = lists_program(seed);
        let plan = match compile(&source, None) { Ok(plan) => plan, Err(error) => { failures.push((seed, error)); continue } };
        compiled += 1;
        check_either(plan.clone(), &format!("lists{seed}"), 2, seed, &combos);
        let lane = lanes::plan(&plan, Options::ALL).unwrap();
        if lane.vectors > 0 && !lane.gathers.is_empty() { gathered += 1; } else {
            let saved = directory(&format!("lists{seed}.aud"));
            std::fs::write(&saved, &source).unwrap();
            eprintln!("lists{seed}: no gathered vector ({}): {:?}", saved.display(), lane.remarks);
        }
    }
    eprintln!("per-voice argument programs: {compiled} compiled and checked, {gathered} with gathered lanes, frontend rejected {failures:?}");
    assert!(compiled * 6 >= seeds as usize * 5, "the generator should produce valid programs: {failures:?}");
    assert!(gathered * 10 >= compiled * 7, "most should gather: {gathered}/{compiled}");
}

#[test]
fn discarded_mixes_late_gathers_and_gathered_commits_match() {
    let mut combos = vec![MAIN[0], MAIN[1], MAIN[2]];
    if avx2() { combos.push(Options::WIDE); }
    let dead_classes = |lane: &lanes::LanePlan| (0..lane.classes.len()).filter(|c| !lane.class_live(*c)).count();
    // CL05 review, M1: a voice group whose mix nothing reads. Its classes are not computed (they read scalars that
    // are not either); its state still is. Each failed to build before the fix.
    let voice = "processor V {\n    input a: f32;\n    state p: f32 = 0.0;\n    output y: f32;\n    process {\n        y = p * a;\n        p <- p + 0.125;\n    }\n}\n\n";
    let group = |call: &str| format!("{voice}processor G {{\n    param level: f32 = 0.5;\n    voices v: V[4];\n    output y: f32;\n    process {{\n        let unused = {call};\n        y = level;\n    }}\n}}\n");
    let gathered = group("v(a: [level * 1.5, level * 2.5, level * 3.5, level * 4.5])");
    for (name, source) in [("dead-gathered", gathered.clone()), ("dead-shared", group("v(a: level * 1.5)"))] {
        let plan = check_either(compile(&source, None).unwrap(), name, 4, 870, &combos);
        let lane = lanes::plan(&plan, Options::ALL).unwrap();
        assert!(lane.vectors == 1 && dead_classes(&lane) > 0 && lane.states.len() == 1, "{name}: {}", lane.dump());
    }
    // The reviewer's composed program: a processor's output bound to `_` is the group's mix.
    let composed = "processor Voice {\n    input pitch: f32;\n    input gain: f32;\n    state phase: f32 = 0.0;\n    output y: f32;\n    process {\n\
        y = sin2pi(phase) * gain;\n        let next = phase + pitch / sample_rate;\n        phase <- select(next >= 1.0, next - 1.0, next);\n    }\n}\n\n\
        processor Bank {\n    input base: f32;\n    input level: f32;\n    voices v: Voice[4];\n    output mix: f32;\n    output dry: f32;\n    process {\n\
        mix = v(pitch: [base, base * 1.5, base * 2.0, base * 3.0], gain: [level, level * 0.5, level * 0.25, level * 0.125]);\n        dry = base * 0.001;\n    }\n}\n\n\
        processor Top {\n    param base: f32 = 220.0;\n    param level: f32 = 0.5;\n    node bank: Bank;\n    output y: f32;\n    process {\n\
        let (_, dry) = bank(base: base, level: level);\n        y = dry;\n    }\n}\n";
    let plan = check_either(compile(composed, None).unwrap(), "dead-composed", 4, 871, &combos);
    assert!(dead_classes(&lanes::plan(&plan, Options::ALL).unwrap()) > 0);
    // Voice 0's output read by the parent too (a Plan built by hand): its classes are live in lane 0 only, so every
    // lane is computed, and lane 1's gathered argument with it.
    let mut plan = compile(&gathered, None).unwrap();
    let output0 = musicalqlang::compile(&gathered, None).unwrap().voices[0].voices[0].outputs[0];
    let old = plan.output;
    plan.values.push(musicalqcompiler::plan::Located { instruction: Instruction::Binary(musicalqcompiler::plan::Arithmetic::Add, old, output0), span: Default::default() });
    plan.output = plan.values.len() - 1;
    plan.verify().unwrap();
    let plan = check_plan(plan, "dead-but-lane0", 4, 872, &combos);
    assert_eq!(dead_classes(&lanes::plan(&plan, Options::ALL).unwrap()), 0);
    // CL05 review, m2: a hand-written sum whose voice A reads, per lane, a value computed after A's first member. The
    // whole-cone proof refuses that gather (setup runs in Plan order); the program builds and matches unpacked.
    let order = "processor T {\n    param f: f32 = 0.5;\n    param g: f32 = 0.25;\n    state p: f32 = 0.0;\n    state q: f32 = 0.0;\n    output y: f32;\n\
        process {\n        let fa = f * 2.0;\n        let ma = fa * 3.0;\n        let gb = g * 2.0;\n        let mb = gb * 3.0;\n\
        let oa = tanh(p + ma + gb);\n        let ob = tanh(q + mb + fa);\n        let s = 0.0 + oa + ob;\n        y = s;\n        p <- oa * 0.5;\n        q <- ob * 0.5;\n    }\n}\n";
    let plan = check(order, "late-gather", 4, 873, &combos);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert!(lane.remarks.iter().any(|r| r.contains("gathers a value computed after the class begins")), "{:?}", lane.remarks);
    // CL05 review, m3: a voice without a rest clause that commits an input it is handed per voice (`heard <- on`).
    let commits = "processor V {\n    input on: f32;\n    input pitch: f32;\n    state heard: f32 = 0.0;\n    state phase: f32 = 0.0;\n    output y: f32;\n\
        process {\n        let started = on != heard;\n        heard <- on;\n        let dt = pitch / sample_rate;\n\
        phase <- select(started, 0.0, select(phase + dt >= 1.0, phase + dt - 1.0, phase + dt));\n        y = sin2pi(phase) * (on - heard);\n    }\n}\n\n\
        processor G {\n    param tempo: f32 = 400.0;\n    state clock: f32 = 0.0;\n    state n: f32 = 0.0;\n    voices v: V[6];\n    output y: f32;\n\
        process {\n        let tick = clock >= 1.0;\n        clock <- select(tick, clock - 1.0, clock) + tempo / sample_rate;\n        n <- select(tick, n + 1.0, n);\n\
        y = v(on: [n, n + 1.0, n * 2.0, n - 1.0, n + 3.0, n * 0.5], pitch: [220.0, 330.0, 440.0, 550.0, 660.0, 770.0]);\n    }\n}\n";
    let plan = check_either(compile(commits, None).unwrap(), "gathered-commits", 6, 874, &combos);
    let lane = lanes::plan(&plan, Options::ALL).unwrap();
    assert!(lane.states.iter().filter(|s| matches!(s.commit, Some(lanes::Commit::Gather(_)))).count() == 2, "{}", lane.dump());
}

#[test]
fn voice_guard_admits_rest_on_parent_values_and_its_own_modules_and_refuses_another_voices() {
    use musicalqlang::ir::Op;
    // synth.aud's rest reads the voice's note-counter inputs, which are its sequencer's state: the parent's values.
    let program = musicalqlang::compile(include_str!("fixtures/lanes/synth.aud"), None).unwrap();
    Plan::lower(&program).unwrap();
    // Above the fold's start the walk is whole. Make voice 0's rest read an envelope's state where it read its own
    // `heard_on`. Until CL20 its own envelope was refused too; language D039 lets a rest ask its own modules, so now
    // only another voice's envelope is refused (tests/cl20_rests_and_voice_places.rs).
    let slot = |name: &str| program.states.iter().position(|s| s.name == name).unwrap_or_else(|| panic!("no state {name}"));
    let heard = slot("Synth.v[0].heard_on");
    let rest = program.voices[0].voices[0].rest.unwrap();
    let swapped = |child: usize| {
        let mut changed_program = program.clone();
        let mut pending = vec![rest];
        let mut changed = 0;
        while let Some(id) = pending.pop() {
            if let Op::State(s) = changed_program.nodes[id].op { if s == heard { changed_program.nodes[id].op = Op::State(child); changed_program.nodes[id].owner = Some(program.states[child].owner.clone()); changed += 1; } }
            pending.extend(changed_program.nodes[id].op.deps());
        }
        assert!(changed > 0);
        changed_program
    };
    Plan::lower(&swapped(slot("Synth.v[0].env.seen_on"))).unwrap();
    let error = Plan::lower(&swapped(slot("Synth.v[1].env.seen_on"))).unwrap_err();
    assert!(error.contains("rest reads foreign/child state"), "{error}");
}
