//! CL18 (Claude, 2026-11-14): the operators of the language's D029 to D035: `sqrt`, `abs` (f32 and i32), `min`,
//! `max` (f32 and i32), `to_i32`, and the i32 bit operators `& | ^ << >> >>>` and `!`. The pin is a snapshot commit
//! of the language session's uncommitted work (`LANGUAGE_REVISION`, `src/lib.rs`).
//!
//! Expectations are the LANGUAGE's own definitions, called directly: `musicalqlang::ir::fold_node` for every i32
//! form, and `module_f32`, `module_sqrt` and `module_to_i32` (each one SSE instruction under MXCSR 0x9FC0) for the
//! f32 forms. `fold_node` is not used for the f32 forms because it canonicalizes its result as the frontend's
//! constant folder must, and a module does not. i32 results are read exactly, as state words after single frames.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance}, lanes, module,
    plan::{Instruction, PairOp, Plan, UnaryOp}, public::{self, Storage}, reference::Evaluator, llvm_lanes};
use musicalqlang::ir::{fold_node, module_f32, module_sqrt, module_to_i32, Op, Program, Value};
use std::{fs, path::{Path, PathBuf}, process::Command};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL18"))
        .join("operators").join(name)
}

const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);

/// The internal builds every program here is run through: the `llvm` block and tick at -O3, the block at -O0, and
/// the `llvm-lanes` kernel at -O3 and -O0.
const BUILDS: [(Backend, u8, ExecutionMode); 5] = [(Backend::Llvm, 3, ExecutionMode::Block), (Backend::Llvm, 3, ExecutionMode::Tick),
    (Backend::Llvm, 0, ExecutionMode::Block), (LANES, 3, ExecutionMode::Block), (LANES, 0, ExecutionMode::Block)];

fn instance(name: &str, plan: &Plan, backend: Backend, opt: u8, mode: ExecutionMode) -> Instance {
    let built = artifact::build(plan, backend, &directory(&format!("{name}-{}-O{opt}", backend.name())), opt)
        .unwrap_or_else(|error| panic!("{name} {} O{opt}: {error}", backend.name()));
    let mut instance = unsafe { Instance::load(&built.dll, plan, 48000.0).unwrap() };
    instance.set_execution_mode(mode);
    instance
}

/// The language's value of an i32 operator: `fold_node` on constant operands.
fn fold(op: &str, operands: &[i32]) -> i32 {
    let known: Vec<Option<Value>> = operands.iter().map(|v| Some(Value::I32(*v))).collect();
    let node = if operands.len() == 1 { Op::Unary(op.into(), 0) } else { Op::Binary(op.into(), 0, 1) };
    match fold_node(&node, &known) { Some(Value::I32(v)) => v, other => panic!("{op} {operands:?} folded to {other:?}") }
}

/// Source text of an operator applied to operands named `a` and `b`.
fn text(op: &str, a: &str, b: &str) -> String {
    match op { "min" | "max" => format!("{op}({a}, {b})"), "abs" => format!("abs({a})"), "!" => format!("!{a}"), _ => format!("{a} {op} {b}") }
}

/// Words of every kind an i32 operator distinguishes: zero, the two ones, both ends, shift counts around 32, and
/// two alternating patterns.
const SPECIAL: [i32; 12] = [0, 1, -1, i32::MIN, i32::MAX, 31, 32, 33, -32, 5, 0x5555_5555, 0xAAAA_AAAAu32 as i32];

fn unary(op: &str) -> bool { matches!(op, "abs" | "!") }

/// Two i32 states that step through pseudo-random words (existing wrapping multiply and add), a result state `r`
/// for the operator on them, twelve states `k` that are never written and hold `SPECIAL`, a result state per
/// special operand or pair of operands, and the result converted to f32 as the output.
fn ints(op: &str) -> String {
    let mut s = String::from("processor Ints {\n    state a: i32 = 1;\n    state b: i32 = 7;\n    state r: i32 = 0;\n");
    for (i, k) in SPECIAL.iter().enumerate() { s.push_str(&format!("    state k{i}: i32 = 0x{:08X};\n", *k as u32)); }
    let pairs: Vec<(usize, usize)> = if unary(op) { (0..SPECIAL.len()).map(|i| (i, i)).collect() }
        else { (0..SPECIAL.len()).flat_map(|i| (0..SPECIAL.len()).map(move |j| (i, j))).collect() };
    for (n, _) in pairs.iter().enumerate() { s.push_str(&format!("    state s{n}: i32 = 0;\n")); }
    s.push_str("    output y: sample;\n    process {\n        a <- a * 1664525 + 1013904223;\n        b <- b * 22695477 + 1;\n");
    s.push_str(&format!("        r <- {};\n", text(op, "a", "b")));
    for (n, (i, j)) in pairs.iter().enumerate() { s.push_str(&format!("        s{n} <- {};\n", text(op, &format!("k{i}"), &format!("k{j}")))); }
    s.push_str(&format!("        y = to_f32({});\n    }}\n}}\n", text(op, "a", "b")));
    s
}

fn slot(program: &Program, name: &str) -> usize {
    program.states.iter().position(|s| s.name == name || s.name.ends_with(&format!(".{name}"))).unwrap_or_else(|| panic!("state {name}"))
}

#[test]
fn integer_operators_follow_the_language_on_every_class_of_word() {
    for (tag, op) in [("min", "min"), ("max", "max"), ("and", "&"), ("or", "|"), ("xor", "^"), ("shl", "<<"), ("sar", ">>"), ("shr", ">>>"), ("abs", "abs"), ("not", "!")] {
        let source = ints(op);
        let program = musicalqlang::compile(&source, None).unwrap_or_else(|error| panic!("{op}: {}", error.diagnostic("source", &source)));
        let plan = compile(&source, None).unwrap();
        assert_eq!(module::identity_version(&plan), 9, "{op}");
        let (a_slot, b_slot, r_slot, first) = (slot(&program, "a"), slot(&program, "b"), slot(&program, "r"), slot(&program, "s0"));
        let operands = |a: i32, b: i32| if unary(op) { vec![a] } else { vec![a, b] };
        // The model: the two generators, and the language's fold of the operator on what they held before the tick.
        let frames = 300;
        let (mut a, mut b) = (1i32, 7i32);
        let mut want: Vec<(i32, i32, i32)> = Vec::new();
        for _ in 0..frames {
            let r = fold(op, &operands(a, b));
            a = a.wrapping_mul(1664525).wrapping_add(1013904223);
            b = b.wrapping_mul(22695477).wrapping_add(1);
            want.push((a, b, r));
        }
        let specials: Vec<i32> = if unary(op) { SPECIAL.iter().map(|k| fold(op, &[*k])).collect() }
            else { SPECIAL.iter().flat_map(|i| SPECIAL.iter().map(move |j| (*i, *j))).map(|(i, j)| fold(op, &[i, j])).collect() };
        let check = |label: &str, frame: usize, state: &[u32], y: f32| {
            let (a, b, r) = want[frame];
            assert_eq!((state[a_slot] as i32, state[b_slot] as i32), (a, b), "{op} {label}: generators after frame {frame}");
            assert_eq!(state[r_slot] as i32, r, "{op} {label}: result after frame {frame}");
            assert_eq!(y.to_bits(), (r as f32).to_bits(), "{op} {label}: output of frame {frame}");
            for (n, special) in specials.iter().enumerate() {
                assert_eq!(state[first + n] as i32, *special, "{op} {label}: special case {n} after frame {frame}");
            }
        };
        // The reference evaluator.
        let mut evaluator = Evaluator::new(&plan);
        for frame in 0..frames {
            let y = evaluator.tick(&plan, 0.0, 48000.0);
            let state: Vec<u32> = evaluator.state().iter().map(|word| word.to_bits()).collect();
            check("reference", frame, &state, y);
        }
        // Every build, one frame at a time, so that every result word is read.
        for (backend, opt, mode) in BUILDS {
            let label = format!("{} O{opt} {mode:?}", backend.name());
            let mut instance = instance(tag, &plan, backend, opt, mode);
            for frame in 0..frames {
                let mut y = [f32::NAN];
                instance.process(&[], &mut y).unwrap();
                check(&label, frame, instance.state(), y[0]);
            }
            // And in blocks of other sizes, where the state is carried in registers between frames.
            instance.reset();
            let mut outputs = vec![f32::NAN; frames];
            let mut at = 0;
            for count in [1usize, 7, 64, 100, 128] { instance.process(&[], &mut outputs[at..at + count]).unwrap(); at += count; }
            assert_eq!(at, frames);
            for frame in 0..frames { assert_eq!(outputs[frame].to_bits(), (want[frame].2 as f32).to_bits(), "{op} {label}: blocks, frame {frame}"); }
            assert_eq!(instance.state()[r_slot] as i32, want[frames - 1].2, "{op} {label}: blocks, last result");
        }
    }
}

/// Floats of every class the f32 operators distinguish, the neighbourhoods of the i32 bounds for `to_i32`, and a
/// spread of raw words and of ordinary values.
fn floats() -> Vec<f32> {
    let mut words: Vec<u32> = vec![0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x807f_ffff, 0x0080_0000, 0x8080_0000, 0x7f80_0000, 0xff80_0000,
        0x7fc0_0000, 0xffc0_0000, 0x7fa0_0001, 0xffa0_0001, 0x7f7f_ffff, 0xff7f_ffff, 0x3f80_0000, 0xbf80_0000, 0x3f7f_ffff, 0x3f80_0001,
        0x4000_0000, 0x4080_0000, 0x4110_0000, 0x3e80_0000, 0x3f00_0000, 0xbf00_0000, 0x3fc0_0000, 0xbfc0_0000, 0x4020_0000, 0xc020_0000];
    for bound in [2147483648.0f32, -2147483648.0, 2147483520.0, -2147483904.0, 16777216.0, -16777217.0, 0.99999994, -0.99999994, 1.5, -1.5, 2.5, -2.5] {
        for word in [bound.to_bits().wrapping_sub(1), bound.to_bits(), bound.to_bits().wrapping_add(1)] { words.push(word); }
    }
    let mut state = 0x2545_f491u32;
    for _ in 0..1500 {
        state ^= state << 13; state ^= state >> 17; state ^= state << 5;
        words.push(state);
        words.push(((state >> 8) as f32 / 16_777_216.0 * 9.0 - 4.5).to_bits());
        words.push(((state >> 4) as f32 * 37.0 - 5.0e9).to_bits());
    }
    words.into_iter().map(f32::from_bits).collect()
}

/// One input, one parameter, an i32 state that receives `r`, and `y` as the output.
fn floats_source(y: &str, r: &str) -> String {
    format!("processor Floats {{\n    input x: sample;\n    param p: f32 = 0.0;\n    state r: i32 = 0;\n    output y: sample;\n    process {{\n        r <- {r};\n        y = {y};\n    }}\n}}\n")
}

#[test]
fn float_operators_and_the_conversion_follow_the_language_on_every_class_of_float() {
    // Per program: the output expression and its model, and the i32 state's expression and its model. `exact` says
    // whether a NaN result must also have the model's payload: every operator here but `sqrt` copies a word.
    type Model = (&'static str, &'static str, fn(f32, f32) -> f32, &'static str, fn(f32, f32) -> i32, bool);
    let programs: [Model; 7] = [
        ("sqrt", "sqrt(x)", |x, _| module_sqrt(x), "to_i32(sqrt(x))", |x, _| module_to_i32(module_sqrt(x)), false),
        ("abs", "abs(x)", |x, _| f32::from_bits(x.to_bits() & 0x7fff_ffff), "to_i32(abs(x))", |x, _| module_to_i32(f32::from_bits(x.to_bits() & 0x7fff_ffff)), true),
        ("min-xp", "min(x, p)", |x, p| module_f32("min", x, p), "to_i32(min(x, p))", |x, p| module_to_i32(module_f32("min", x, p)), true),
        ("min-px", "min(p, x)", |x, p| module_f32("min", p, x), "to_i32(min(p, x))", |x, p| module_to_i32(module_f32("min", p, x)), true),
        ("max-xp", "max(x, p)", |x, p| module_f32("max", x, p), "to_i32(max(x, p))", |x, p| module_to_i32(module_f32("max", x, p)), true),
        ("max-px", "max(p, x)", |x, p| module_f32("max", p, x), "to_i32(max(p, x))", |x, p| module_to_i32(module_f32("max", p, x)), true),
        ("to-i32", "to_f32(to_i32(x))", |x, _| module_to_i32(x) as f32, "to_i32(x)", |x, _| module_to_i32(x), true),
    ];
    let inputs = floats();
    let parameters: Vec<f32> = [0u32, 0x8000_0000, 0x3f80_0000, 0xbfc0_0000, 0x0000_1234, 0x8000_1234, 0x7fc0_0000, 0x7fa0_0001, 0x7f80_0000, 0xff80_0000, 0x7f7f_ffff, 0x4f00_0000, 0xcf00_0001]
        .into_iter().map(f32::from_bits).collect();
    for (name, y, model, r, state_model, exact) in programs {
        let source = floats_source(y, r);
        let program = musicalqlang::compile(&source, None).unwrap_or_else(|error| panic!("{name}: {}", error.diagnostic("source", &source)));
        let plan = compile(&source, None).unwrap();
        assert_eq!(module::identity_version(&plan), 9, "{name}");
        let r_slot = slot(&program, "r");
        let same = |got: f32, want: f32| got.to_bits() == want.to_bits() || (!exact && got.is_nan() && want.is_nan());
        // A program that does not read `p` is run for one parameter value.
        let parameters: &[f32] = if y.contains('p') { &parameters } else { &parameters[..1] };
        let wanted: Vec<Vec<f32>> = parameters.iter().map(|p| inputs.iter().map(|x| model(*x, *p)).collect()).collect();
        for (&p, want) in parameters.iter().zip(&wanted) {
            let label = format!("{name} p={:08x}", p.to_bits());
            let mut evaluator = Evaluator::new(&plan);
            evaluator.parameters_mut()[0] = p;
            for (frame, x) in inputs.iter().enumerate() {
                let got = evaluator.tick(&plan, *x, 48000.0);
                assert!(same(got, want[frame]), "{label} reference: x={:08x} gave {:08x}, the language {:08x}", x.to_bits(), got.to_bits(), want[frame].to_bits());
                assert_eq!(evaluator.state()[r_slot].to_bits() as i32, state_model(*x, p), "{label} reference: state for x={:08x}", x.to_bits());
            }
        }
        // Each build is made once and run for every parameter value.
        for (backend, opt, mode) in BUILDS {
            let mut instance = instance(name, &plan, backend, opt, mode);
            for (&p, want) in parameters.iter().zip(&wanted) {
                let label = format!("{name} p={:08x} {} O{opt} {mode:?}", p.to_bits(), backend.name());
                instance.reset();
                instance.parameters_mut()[0] = p;
                let mut got = vec![f32::from_bits(0x7fc0_1545); inputs.len()];
                for (x, y) in inputs.chunks(1000).zip(got.chunks_mut(1000)) { instance.process(x, y).unwrap(); }
                for (frame, x) in inputs.iter().enumerate() {
                    assert!(same(got[frame], want[frame]), "{label}: x={:08x} gave {:08x}, the language {:08x}", x.to_bits(), got[frame].to_bits(), want[frame].to_bits());
                }
                // The i32 state, read after single frames, for the first inputs: every special word is among them.
                instance.reset();
                for x in &inputs[..96] {
                    let mut y = [0.0f32];
                    instance.process(std::slice::from_ref(x), &mut y).unwrap();
                    assert_eq!(instance.state()[r_slot] as i32, state_model(*x, p), "{label}: state for x={:08x}", x.to_bits());
                }
            }
        }
    }
}

#[test]
fn log2_and_clamp_lower_through_every_build_and_equal_the_reference() {
    // D032's `log2` is defined in the language's own source over operators that existed before, and D030's `clamp`
    // is `min(max(x, lo), hi)`, so neither is an operator here: both arrive as ordinary values. Every build must give
    // the reference evaluator's word for them, including at the inputs the language session named as the ones a
    // wrong constant or a reordered sum shows first (0x3FB467BC, and the recentring threshold 0x3FB504F2..4).
    let mut inputs = floats();
    inputs.extend([0x3FB4_67BCu32, 0x3FB5_04F2, 0x3FB5_04F3, 0x3FB5_04F4, 0x3F80_0000, 0x4000_0000, 0x0080_0000, 0x7F7F_FFFF].into_iter().map(f32::from_bits));
    for (name, y) in [("log2", "log2(x)"), ("clamp", "clamp(x, -0.5, p)"), ("log2-clamp", "log2(clamp(abs(x), 0.001, 1000.0)) * p")] {
        let source = floats_source(y, "to_i32(x)");
        let plan = compile(&source, None).unwrap_or_else(|error| panic!("{name}: {error}"));
        for p in [0.75f32, -2.0] {
            let mut evaluator = Evaluator::new(&plan);
            evaluator.parameters_mut()[0] = p;
            let want: Vec<f32> = inputs.iter().map(|x| evaluator.tick(&plan, *x, 48000.0)).collect();
            for (backend, opt, mode) in BUILDS {
                let mut instance = instance(name, &plan, backend, opt, mode);
                instance.parameters_mut()[0] = p;
                let mut got = vec![f32::from_bits(0x7fc0_1545); inputs.len()];
                for (x, y) in inputs.chunks(1000).zip(got.chunks_mut(1000)) { instance.process(x, y).unwrap(); }
                for (frame, x) in inputs.iter().enumerate() {
                    assert!(got[frame].to_bits() == want[frame].to_bits() || (got[frame].is_nan() && want[frame].is_nan()),
                        "{name} p={p} {} O{opt} {mode:?}: x={:08x} gave {:08x}, the reference {:08x}", backend.name(), x.to_bits(), got[frame].to_bits(), want[frame].to_bits());
                }
            }
        }
    }
}

/// A voice that uses every operator on values of its own: two i32 generators seeded by an input it is handed, the
/// bit operators and the i32 `min`, `max`, `abs` and `!` on them, `to_i32` of a float of its own, and `sqrt`, `abs`,
/// `min` and `max` on floats. `acc` and `level` are per-voice state the operators feed.
const VOICE: &str = "processor Voice {\n    input seed: f32;\n    input drive: f32;\n    state a: i32 = 3;\n    state b: i32 = 11;\n    state acc: i32 = 0;\n    state level: f32 = 0.0;\n    output y: sample;\n    process {\n        a <- a * 1664525 + to_i32(seed * 1013.0);\n        b <- b * 22695477 + 12345;\n        let mixed = (min(a, b) ^ max(a, b >> (a & 7))) + ((a << b) | ((b >>> a) & !abs(a)));\n        acc <- acc + mixed;\n        let f = to_f32(mixed >> 9) * 0.0000011920929;\n        let shaped = min(max(f * drive, -0.75), sqrt(abs(f) + seed * 0.03125));\n        level <- level * 0.5 + shaped;\n        y = level + sqrt(abs(to_f32(to_i32(shaped * 1000.0)))) * 0.001;\n    }\n}\n";

fn group(voices: usize) -> String {
    let seeds: Vec<String> = (0..voices).map(|k| format!("{:.2}", 1.0 + k as f32 * 1.75)).collect();
    let drives: Vec<String> = (0..voices).map(|k| format!("{:.3}", 0.5 + k as f32 * 0.375)).collect();
    format!("{VOICE}\nprocessor Group {{\n    voices v: Voice[{voices}];\n    output y: sample;\n    process {{\n        y = v(seed: [{}], drive: [{}]);\n    }}\n}}\n", seeds.join(", "), drives.join(", "))
}

#[test]
fn voices_that_use_the_operators_pack_into_lanes_and_equal_the_reference() {
    for voices in [5usize, 8] {
        let source = group(voices);
        let plan = compile(&source, Some("Group")).unwrap_or_else(|error| panic!("{voices}: {error}"));
        let frames = 2000;
        let mut evaluator = Evaluator::new(&plan);
        let want: Vec<u32> = (0..frames).map(|_| evaluator.tick(&plan, 0.0, 48000.0).to_bits()).collect();
        let want_state: Vec<u32> = evaluator.state().iter().map(|word| word.to_bits()).collect();
        assert!(want.iter().filter(|word| *word & 0x7fff_ffff != 0).count() > frames / 2, "{voices}: a silent program checks little");
        let mut wide_options = lanes::Options::WIDE;
        wide_options.probe_depth = 0;
        for (name, backend) in [("llvm", Backend::Llvm), ("lanes", LANES), ("wide", Backend::LlvmLanes(wide_options))] {
            // AVX2 kernels run only where the processor has AVX2.
            if name == "wide" && !std::is_x86_feature_detected!("avx2") { continue; }
            for opt in [3u8, 0] { for chunks in [&[4096usize][..], &[1], &[7, 61, 3, 128]] {
                let mut instance = instance(&format!("voices{voices}-{name}"), &plan, backend, opt, ExecutionMode::Block);
                let mut got = vec![f32::from_bits(0x7fc0_1545); frames];
                let (mut at, mut turn) = (0, 0);
                while at < frames {
                    let count = chunks[turn % chunks.len()].min(frames - at);
                    instance.process(&[], &mut got[at..at + count]).unwrap();
                    at += count; turn += 1;
                }
                let got: Vec<u32> = got.iter().map(|sample| sample.to_bits()).collect();
                assert_eq!(got, want, "{voices} voices, {name} O{opt} {chunks:?}");
                assert_eq!(instance.state(), &want_state[..], "{voices} voices, {name} O{opt} {chunks:?}: state");
            }}
        }
        // The lanes kernel really packs the operators: the plan has vectors, and the text has each vector form.
        let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
        assert!(lane.vectors >= 1, "{}", lane.dump());
        let packed = |op: fn(&Instruction) -> bool| lane.classes.iter().any(|class| op(&plan.values[class.members[0]].instruction));
        for (what, found) in [
            ("sqrt", packed(|i| matches!(i, Instruction::Unary(UnaryOp::Sqrt, _)))), ("abs", packed(|i| matches!(i, Instruction::Unary(UnaryOp::Abs, _)))),
            ("i32 abs", packed(|i| matches!(i, Instruction::Unary(UnaryOp::IntAbs, _)))), ("to_i32", packed(|i| matches!(i, Instruction::Unary(UnaryOp::ToI32, _)))),
            ("!", packed(|i| matches!(i, Instruction::Unary(UnaryOp::IntNot, _)))), ("min", packed(|i| matches!(i, Instruction::Pair(PairOp::Min, ..)))),
            ("max", packed(|i| matches!(i, Instruction::Pair(PairOp::Max, ..)))), ("i32 min", packed(|i| matches!(i, Instruction::Pair(PairOp::IntMin, ..)))),
            ("i32 max", packed(|i| matches!(i, Instruction::Pair(PairOp::IntMax, ..)))), ("&", packed(|i| matches!(i, Instruction::Pair(PairOp::And, ..)))),
            ("|", packed(|i| matches!(i, Instruction::Pair(PairOp::Or, ..)))), ("^", packed(|i| matches!(i, Instruction::Pair(PairOp::Xor, ..)))),
            ("<<", packed(|i| matches!(i, Instruction::Pair(PairOp::Shl, ..)))), (">>", packed(|i| matches!(i, Instruction::Pair(PairOp::Sar, ..)))),
            (">>>", packed(|i| matches!(i, Instruction::Pair(PairOp::Shr, ..)))),
        ] { assert!(found, "{voices} voices: {what} is not in a lane class\n{}", lane.dump()); }
        let text = fs::read_to_string(directory(&format!("voices{voices}-lanes-llvm-lanes-O3")).join("llvm-lanes.ll")).unwrap();
        for form in ["constrained.sqrt.v4f32", "\"minps $2, $0\"", "\"maxps $2, $0\"", "\"cvttps2dq $1, $0\"", "shl <4 x i32>", "ashr <4 x i32>", "lshr <4 x i32>"] {
            assert!(text.contains(form), "{voices} voices: the lanes text has no {form}");
        }
        if std::is_x86_feature_detected!("avx2") {
            let text = fs::read_to_string(directory(&format!("voices{voices}-wide-llvm-lanes-O3")).join("llvm-lanes.ll")).unwrap();
            if voices == 8 {
                for form in ["constrained.sqrt.v8f32", "\"vminps $2, $0, $0\"", "\"vmaxps $2, $0, $0\"", "\"vcvttps2dq $1, $0\"", "shl <8 x i32>"] {
                    assert!(text.contains(form), "8 voices: the wide lanes text has no {form}");
                }
            }
        }
    }
}

#[test]
fn a_clamp_of_an_absolute_value_keeps_its_subnormal_word_in_lanes() {
    // `abs` copies its operand's low 31 bits, so a subnormal stays one, and a select must hand its chosen arm on
    // bit for bit. On vectors LLVM turns `select(m > cap, cap, m)` into `minps` at -O3, which under the kernel's
    // MXCSR returns a subnormal `m` as zero; the lanes emitter guards a select whose arm may be subnormal, and has
    // to know that `abs` may hand one on. (The scalar kernels compare with a constrained operation, which LLVM does
    // not turn into `minss`.)
    let source = "processor Voice {\n    input cap: f32;\n    state raw: f32 = -1e-40;\n    state held: f32 = 0.0;\n    state n: f32 = 0.0;\n    output y: sample;\n    process {\n        let m = abs(raw);\n        held <- select(m > cap, cap, m);\n        n <- n + 1.0;\n        y = n * 0.001 + held;\n    }\n}\n\nprocessor Group {\n    voices v: Voice[4];\n    output y: sample;\n    process {\n        y = v(cap: [1.0, 2.0, 0.5, 3.0]);\n    }\n}\n";
    let program = musicalqlang::compile(source, Some("Group")).unwrap();
    let plan = compile(source, Some("Group")).unwrap();
    let held: Vec<usize> = program.states.iter().enumerate().filter(|(_, s)| s.name.ends_with("held")).map(|(i, _)| i).collect();
    assert_eq!(held.len(), 4);
    let subnormal = 1e-40f32.to_bits();
    assert!(subnormal != 0 && subnormal & 0x7f80_0000 == 0, "the literal is a subnormal");
    let mut evaluator = Evaluator::new(&plan);
    for _ in 0..3 { evaluator.tick(&plan, 0.0, 48000.0); }
    for slot in &held { assert_eq!(evaluator.state()[*slot].to_bits(), subnormal, "reference"); }
    let lane = lanes::plan(&plan, lanes::Options::ALL).unwrap();
    assert!(lane.vectors >= 1, "{}", lane.dump());
    for (backend, opt) in [(Backend::Llvm, 3u8), (LANES, 3), (LANES, 0)] {
        let mut instance = instance("subnormal-abs", &plan, backend, opt, ExecutionMode::Block);
        let mut output = [0.0f32; 3];
        instance.process(&[], &mut output).unwrap();
        for slot in &held { assert_eq!(instance.state()[*slot], subnormal, "{} O{opt}: the held word", backend.name()); }
    }
}

#[test]
fn every_operator_has_its_own_identity() {
    // Two Plans that differ only in the operator must not share an identity: a host compares identities.
    let expressions = ["sqrt(x)", "abs(x)", "min(x, 0.5)", "max(x, 0.5)", "to_f32(to_i32(x))", "to_f32(abs(to_i32(x)))", "to_f32(!to_i32(x))",
        "to_f32(min(to_i32(x), 9))", "to_f32(max(to_i32(x), 9))", "to_f32(to_i32(x) & 9)", "to_f32(to_i32(x) | 9)", "to_f32(to_i32(x) ^ 9)",
        "to_f32(to_i32(x) << 9)", "to_f32(to_i32(x) >> 9)", "to_f32(to_i32(x) >>> 9)"];
    let identities: Vec<Vec<u8>> = expressions.iter().map(|expression| {
        let source = format!("processor P {{\n    input x: sample;\n    output y: sample;\n    process {{\n        y = {expression};\n    }}\n}}\n");
        module::identity(&compile(&source, None).unwrap()).unwrap()
    }).collect();
    for i in 0..identities.len() { for j in 0..i {
        assert_ne!(identities[i], identities[j], "{} and {} share an identity", expressions[i], expressions[j]);
    }}
    // The i32 forms above differ from each other only in the operator: same node count, same operands.
    for pair in identities[7..].windows(2) { assert_eq!(pair[0].len(), pair[1].len()); }
}

#[test]
fn restricted_native_routes_keep_operator_refusals_and_older_plan_identities() {
    let message = "emitted only by the llvm and llvm-lanes backends";
    for (name, expression) in [("sqrt", "sqrt(x)"), ("abs", "abs(x)"), ("min", "min(x, 0.5)"), ("max", "max(x, 0.5)"), ("to-i32", "to_f32(to_i32(x))"),
        ("int-abs", "to_f32(abs(to_i32(x)))"), ("not", "to_f32(!to_i32(x))"), ("shift", "to_f32(to_i32(x) << 3)"), ("and", "to_f32(to_i32(x) & 255)"), ("int-min", "to_f32(min(to_i32(x), 9))")] {
        let source = format!("processor P {{\n    input x: sample;\n    output y: sample;\n    process {{\n        y = {expression};\n    }}\n}}\n");
        let program = musicalqlang::compile(&source, None).unwrap();
        let plan = compile(&source, None).unwrap();
        assert_eq!(module::identity_version(&plan), 9, "{name}");
        assert!(plan.dump().starts_with("scalar-tick-v9 "), "{name}: {}", plan.dump());
        assert!(musicalqcompiler::native::encode_allocated(&plan).is_ok(), "{name}: allocated scalar encoding");
        for storage in [Storage::Legacy, Storage::Compact] {
            if storage == Storage::Legacy {
                let layout = public::Layout::new(&program, &plan).unwrap();
                assert!(musicalqcompiler::native_public::encode(&plan, &layout).is_ok(), "{name}: public Legacy scalar encoding");
                assert!(musicalqcompiler::native_public::encode_with_events(&plan, &layout).is_ok(),
                    "{name}: public Legacy direct-event scalar encoding");
                continue;
            }
            let error = public::build_with_options(&program, Backend::Native, &directory(&format!("refused-public-{name}-{storage:?}")), 3, false, storage).err().unwrap();
            assert!(error.contains(message), "{name} public native {storage:?}: {error}");
        }
    }
    // A Plan without one of the operators has the identity version it had: the newest of each earlier kind.
    for (source, version) in [
        ("processor P {\n    input x: sample;\n    output y: sample;\n    process {\n        y = x * 0.5;\n    }\n}\n", 1),
        ("processor P {\n    input x: sample;\n    output y: sample;\n    process {\n        y = select(x > 0.0, x, 0.0 - x);\n    }\n}\n", 2),
        ("processor P {\n    state n: i32 = 0;\n    output y: sample;\n    process {\n        n <- n + 1;\n        y = to_f32(n);\n    }\n}\n", 3),
    ] { assert_eq!(module::identity_version(&compile(source, None).unwrap()), version); }
}

/// A one-channel effect that uses the float operators and the conversion: a clipper with a bit-reduced copy.
const CLIP: &str = "processor Clip {\n    input x: sample;\n    param drive: f32 = 2.0;\n    param steps: f32 = 16.0;\n    state seen: i32 = 0;\n    output y: sample;\n    process {\n        let driven = min(max(x * drive, -1.0), 1.0);\n        let cell = to_i32(driven * steps);\n        seen <- seen ^ (cell << 3) ^ (seen >>> 5);\n        y = sqrt(abs(driven)) * 0.5 + to_f32(cell) / steps * 0.5 + to_f32(seen & 15) * 0.001;\n    }\n}\n";

#[test]
fn a_public_module_with_the_operators_equals_the_reference_through_the_languages_host() {
    let program = musicalqlang::compile(CLIP, None).unwrap();
    let plan = compile(CLIP, None).unwrap();
    let input: Vec<f32> = (0..1500).map(|frame| ((frame * 37 % 211) as f32 / 105.0 - 1.0) * 1.3).collect();
    let mut evaluator = Evaluator::new(&plan);
    let want: Vec<u32> = input.iter().map(|x| evaluator.tick(&plan, *x, 48000.0).to_bits()).collect();
    let want_state: Vec<u32> = evaluator.state().iter().map(|word| word.to_bits()).collect();
    assert!(want.iter().filter(|word| *word & 0x7fff_ffff != 0).count() > 1000);
    let mut built = Vec::new();
    for opt in [3u8, 0] { for events in [false, true] {
        let tag = format!("O{opt}{}", if events { "-events" } else { "" });
        built.push((format!("llvm legacy {tag}"), public::build_with_options(&program, Backend::Llvm, &directory(&format!("clip-legacy-{tag}")), opt, events, Storage::Legacy).unwrap()));
        built.push((format!("llvm ssa {tag}"), public::build_with_options(&program, Backend::Llvm, &directory(&format!("clip-ssa-{tag}")), opt, events, Storage::Ssa).unwrap()));
        built.push((format!("lanes ssa {tag}"), llvm_lanes::build_public(&program, lanes::Options::ALL, &directory(&format!("clip-lanes-{tag}")), opt, events, public::LlvmOptions::default()).unwrap()));
    }}
    for (label, artifact) in &built {
        let module = unsafe { musicalqlang::host::Module::load(&artifact.dll).unwrap() };
        for chunks in [&[1500usize][..], &[1], &[64, 5, 300]] {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            instance.check_identity(&program, &artifact.dll).unwrap();
            let mut got = vec![f32::from_bits(0x7fc0_1545); input.len()];
            let (mut at, mut turn) = (0, 0);
            while at < input.len() {
                let count = chunks[turn % chunks.len()].min(input.len() - at);
                assert_eq!(instance.process(Some(&input[at..at + count]), &mut got[at..at + count]), 0, "{label}");
                at += count; turn += 1;
            }
            let got: Vec<u32> = got.iter().map(|sample| sample.to_bits()).collect();
            assert_eq!(got, want, "{label} {chunks:?}");
            // The public state: header words, then the state slots, then the parameters.
            let header = instance.state_bits().len() - plan.state_initial.len() - plan.parameter_initial.len();
            assert_eq!(&instance.state_bits()[header..header + want_state.len()], &want_state[..], "{label} {chunks:?}: state");
        }
    }
}

#[test]
fn the_command_line_builds_and_renders_a_program_with_the_operators() {
    let audioc = env!("CARGO_BIN_EXE_audioc");
    let root = directory("cli");
    fs::create_dir_all(&root).unwrap();
    let source = root.join("clip.aud");
    fs::write(&source, CLIP).unwrap();
    let run = |arguments: &[&str], out: &str| {
        let output = Command::new(audioc).args(arguments).arg("--out").arg(root.join(out)).output().unwrap();
        (output.status.success(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    };
    let path = source.to_str().unwrap();
    for (out, extra) in [("llvm", vec![]), ("lanes", vec!["--backend", "llvm-lanes"]), ("public", vec!["--abi", "public", "--public-storage", "ssa"])] {
        let mut arguments = vec!["build", path];
        arguments.extend(extra);
        let (ok, text) = run(&arguments, out);
        assert!(ok, "{out}: {text}");
    }
    let input = [-1.0, -0.625, -0.125, 0.0, 0.0625, 0.25, 0.75, 1.0].repeat(32);
    let input_path = root.join("input.wav");
    musicalqcompiler::host::write_wav(&input_path, &input, 48000).unwrap();
    let plan = compile(CLIP, None).unwrap();
    let mut reference = Evaluator::new(&plan);
    let expected: Vec<f32> = input.iter().map(|sample| reference.tick(&plan, *sample, 48000.0)).collect();
    let expected_path = root.join("expected.wav");
    musicalqcompiler::host::write_wav(&expected_path, &expected, 48000).unwrap();
    let expected_bytes = fs::read(expected_path).unwrap();
    let sample_path = input_path.to_str().unwrap();
    for backend in ["native", "native-allocated"] {
        let (ok, text) = run(&["render", path, "--backend", backend, "--input-wav", sample_path], backend);
        assert!(ok, "{backend}: {text}");
        let rendered = fs::read(root.join(backend).join(format!("{backend}.wav"))).unwrap();
        assert_eq!(rendered, expected_bytes, "{backend}: exact WAV");
    }
}

#[test]
fn shifts_by_literal_counts_of_any_size_take_the_low_five_bits() {
    // A count known when the program is compiled reaches LLVM as a constant. A shift by 32 or more is undefined in
    // LLVM (poison), so the count must be masked to its low five bits before the shift, as the language defines it;
    // a count known only at run time would hide a missing mask, because x86 masks it itself.
    let counts = [0i32, 1, 5, 31, 32, 33, 37, 63, 64, 95, -1, -31, -32, i32::MAX, i32::MIN];
    let mut source = String::from("processor Shifts {\n    state a: i32 = 1;\n");
    for (i, _) in counts.iter().enumerate() { for op in ["shl", "sar", "shr"] { source.push_str(&format!("    state {op}{i}: i32 = 0;\n")); } }
    source.push_str("    output y: sample;\n    process {\n        a <- a * 1664525 + 1013904223;\n");
    for (i, count) in counts.iter().enumerate() {
        // A negative count is written as its bit pattern (the language's D034 hexadecimal literal).
        let count = if *count < 0 { format!("0x{:08X}", *count as u32) } else { count.to_string() };
        source.push_str(&format!("        shl{i} <- a << {count};\n        sar{i} <- a >> {count};\n        shr{i} <- a >>> {count};\n"));
    }
    source.push_str("        y = to_f32(a);\n    }\n}\n");
    let program = musicalqlang::compile(&source, None).unwrap_or_else(|error| panic!("{}", error.diagnostic("source", &source)));
    let plan = compile(&source, None).unwrap();
    let slots: Vec<[usize; 3]> = (0..counts.len()).map(|i| [slot(&program, &format!("shl{i}")), slot(&program, &format!("sar{i}")), slot(&program, &format!("shr{i}"))]).collect();
    for (backend, opt, mode) in BUILDS {
        let mut instance = instance("literal-shifts", &plan, backend, opt, mode);
        let mut a = 1i32;
        for frame in 0..40 {
            let mut y = [0.0f32];
            instance.process(&[], &mut y).unwrap();
            for (i, count) in counts.iter().enumerate() {
                let want = [fold("<<", &[a, *count]), fold(">>", &[a, *count]), fold(">>>", &[a, *count])];
                let got = slots[i].map(|s| instance.state()[s] as i32);
                assert_eq!(got, want, "{} O{opt} {mode:?}: frame {frame}, a {a}, count {count}", backend.name());
            }
            a = a.wrapping_mul(1664525).wrapping_add(1013904223);
        }
    }
}
