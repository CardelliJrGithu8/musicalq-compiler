//! CL07 (Claude, 2026-11-11): ring delays with computed tap distances, the D021 voice guard boundary, source
//! imports and the value-bound message.
//!
//! Ring delay expectations are closed forms, not a second ring: every program writes its tick number into the
//! delay, so a tap of distance `d` at tick `t` must return `t - d`, or +0.0 while `t < d`.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance}, module,
    plan::{DelayPolicy, Instruction, Plan, MAX_VALUES}, public, reference::Evaluator};
use musicalqlang::ir::{Op, Type};
use std::{fs, path::{Path, PathBuf}};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL07"))
        .join("ring-delay").join(name)
}

fn ring(source: &str) -> Plan {
    Plan::lower_with_delays(&musicalqlang::compile(source, None).unwrap(), DelayPolicy::Ring).unwrap()
}

/// A program whose delay receives the tick number and whose output is one tap at `distance`.
fn counting(capacity: u32, distance: &str) -> String {
    format!("processor Counting {{\n    state count: i32 = 0;\n    state slow: f32 = 0.25;\n    delay z: sample[{capacity}];\n    output y: sample;\n    process {{\n        y = tap(z, {distance});\n        z <- to_f32(count);\n        count <- count + 1;\n        slow <- slow;\n    }}\n}}\n")
}

/// `t - d`, or +0.0 before the ring holds a value that old.
fn expected(tick: i64, distance: i64) -> f32 {
    if tick >= distance { (tick - distance) as f32 } else { 0.0 }
}

/// Round half to even without floating point: `halves` counts halves, so 3 is 1.5.
fn ties_even(halves: i64) -> i64 {
    let whole = halves.div_euclid(2);
    if halves.rem_euclid(2) == 0 { whole } else if whole % 2 == 0 { whole } else { whole + 1 }
}

struct Case {
    name: &'static str,
    capacity: u32,
    distance: &'static str,
    ticks: usize,
    /// The distance the language's rule gives at tick `t`.
    rule: fn(i64, i64) -> i64,
}

const I32_SWEEP: Case = Case {
    name: "i32-sweep", capacity: 4, distance: "count - 3", ticks: 40,
    rule: |t, c| (t - 3).clamp(1, c),
};

const CASES: &[Case] = &[
    // I32 distances clamp into 1..=capacity, below, inside and above.
    I32_SWEEP,
    Case { name: "i32-descending", capacity: 7, distance: "12 - count", ticks: 40, rule: |t, c| (12 - t).clamp(1, c) },
    Case { name: "i32-one", capacity: 1, distance: "count", ticks: 12, rule: |_, _| 1 },
    Case { name: "i32-wrapping", capacity: 5, distance: "count * 1073741824", ticks: 24,
        rule: |t, c| i64::from((t as i32).wrapping_mul(1 << 30)).clamp(1, c) },
    // F32 distances clamp first and then round to nearest, ties to even: 0.5, 1.0, 1.5, 2.0, 2.5 ...
    Case { name: "f32-ties", capacity: 6, distance: "to_f32(count) * 0.5", ticks: 40,
        rule: |t, c| if t < 2 { 1 } else if t > 2 * c { c } else { ties_even(t) } },
    Case { name: "f32-quarters", capacity: 9, distance: "to_f32(count) * 0.25 + 0.5", ticks: 60,
        // t/4 + 1/2 = (t + 2)/4: exactly representable; nearest integer, ties (odd multiples of 1/2) to even.
        rule: |t, c| if t + 2 < 4 { 1 } else if t + 2 > 4 * c { c } else {
            let quarters = t + 2; let whole = quarters / 4; match quarters % 4 { 0 | 1 => whole, 3 => whole + 1,
                _ => if whole % 2 == 0 { whole } else { whole + 1 } } } },
    Case { name: "f32-nan", capacity: 8, distance: "(slow - slow) / (slow - slow)", ticks: 20, rule: |_, _| 1 },
    Case { name: "f32-positive-infinity", capacity: 8, distance: "1.0 / (slow - slow)", ticks: 20, rule: |_, c| c },
    Case { name: "f32-negative-infinity", capacity: 8, distance: "-1.0 / (slow - slow)", ticks: 20, rule: |_, _| 1 },
    Case { name: "f32-negative", capacity: 8, distance: "0.0 - to_f32(count)", ticks: 20, rule: |_, _| 1 },
    Case { name: "f32-subnormal", capacity: 8, distance: "slow * 1.0e-42", ticks: 20, rule: |_, _| 1 },
    Case { name: "f32-far-above", capacity: 3, distance: "to_f32(count) * 3.0e9 + 2.0", ticks: 20,
        rule: |t, c| if t == 0 { 2 } else { c } },
    // Longer than the 1,024 state words the shift-register lowering can spend, with a far tap.
    Case { name: "long-ring", capacity: 5000, distance: "select(count > -5, 4999, 1)", ticks: 5200, rule: |_, _| 4999 },
    Case { name: "long-ring-f32", capacity: 48000, distance: "slow * 100000.0", ticks: 26000, rule: |_, _| 25000 },
];

fn check(name: &str, case: &Case, actual: &[f32]) {
    assert_eq!(actual.len(), case.ticks);
    for (tick, value) in actual.iter().enumerate() {
        let want = expected(tick as i64, (case.rule)(tick as i64, i64::from(case.capacity)));
        assert_eq!(value.to_bits(), want.to_bits(), "{name} {} tick {tick}: {value} != {want}", case.name);
    }
}

#[test]
fn reference_ring_taps_follow_the_language_rule() {
    for case in CASES {
        let plan = ring(&counting(case.capacity, case.distance));
        assert_eq!(module::identity_version(&plan), 6, "{}", case.name);
        assert_eq!(plan.delays.len(), 1);
        assert_eq!(plan.delays[0].capacity, case.capacity);
        assert_eq!(plan.context_words(), plan.ring_start_word() + case.capacity as usize + 1);
        let mut reference = Evaluator::new(&plan);
        let actual: Vec<f32> = (0..case.ticks).map(|_| reference.tick(&plan, 0.0, 48000.0)).collect();
        check("reference", case, &actual);
    }
}

#[test]
fn llvm_ring_kernels_follow_the_language_rule_in_every_partition() {
    for case in CASES {
        let plan = ring(&counting(case.capacity, case.distance));
        for opt in [0u8, 3] {
            let built = artifact::build(&plan, Backend::Llvm, &directory(&format!("{}-O{opt}", case.name)), opt).unwrap();
            for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
                for chunks in [&[4096usize][..], &[1], &[7, 1, 64, 3]] {
                    let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
                    instance.set_execution_mode(mode);
                    let label = format!("llvm-O{opt}-{mode:?}-{chunks:?}");
                    let render = |instance: &mut Instance| {
                        let mut output = vec![f32::NAN; case.ticks];
                        let (mut at, mut turn) = (0, 0);
                        while at < case.ticks {
                            let frames = chunks[turn % chunks.len()].min(case.ticks - at);
                            instance.process(&[], &mut output[at..at + frames]).unwrap();
                            at += frames; turn += 1;
                        }
                        output
                    };
                    check(&label, case, &render(&mut instance));
                    // The language's reset clears the delay: a second pass must again start from silence.
                    instance.reset();
                    check(&format!("{label}-after-reset"), case, &render(&mut instance));
                    instance.reprepare(44100.0, 512).unwrap();
                    let mut output = vec![f32::NAN; case.ticks.min(512)];
                    instance.process(&[], &mut output).unwrap();
                    for (tick, value) in output.iter().enumerate() {
                        let want = expected(tick as i64, (case.rule)(tick as i64, i64::from(case.capacity)));
                        assert_eq!(value.to_bits(), want.to_bits(), "{label} after reprepare, {} tick {tick}", case.name);
                    }
                }
            }
        }
    }
}

#[test]
fn two_rings_keep_their_own_writes_and_storage() {
    // A closed form for two delays at once (planted fault F13 swapped the two writes and only the single-delay
    // cases noticed, because the feedback test below compares a kernel with the reference, which shared the Plan).
    // Ring `a` receives t and ring `b` receives 100 t, so y(t) = (t - 2) + 100 (t - 3), each term 0 until it exists.
    let source = "processor Pair {\n    state count: i32 = 0;\n    delay a: sample[3];\n    delay b: sample[2000];\n    output y: sample;\n    process {\n        y = tap(a, select(count > -5, 2, 1)) + tap(b, select(count > -5, 3, 1));\n        a <- to_f32(count);\n        b <- to_f32(count) * 100.0;\n        count <- count + 1;\n    }\n}\n";
    let plan = ring(source);
    assert_eq!(plan.delays.iter().map(|delay| delay.capacity).collect::<Vec<_>>(), [3, 2000]);
    let want: Vec<f32> = (0..64i64).map(|t| expected(t, 2) + if t >= 3 { 100.0 * (t - 3) as f32 } else { 0.0 }).collect();
    let mut reference = Evaluator::new(&plan);
    let got: Vec<f32> = (0..64).map(|_| reference.tick(&plan, 0.0, 48000.0)).collect();
    assert_eq!(got, want, "reference");
    for opt in [0u8, 3] {
        let built = artifact::build(&plan, Backend::Llvm, &directory(&format!("pair-O{opt}")), opt).unwrap();
        for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
            let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
            instance.set_execution_mode(mode);
            let mut got = vec![f32::NAN; want.len()];
            instance.process(&[], &mut got[..5]).unwrap();
            instance.process(&[], &mut got[5..]).unwrap();
            assert_eq!(got, want, "llvm O{opt} {mode:?}");
        }
    }
}

const FEEDBACK: &str ="processor Feedback {\n    input x: sample;\n    param time: f32 = 2.5;\n    param amount: f32 = 0.5;\n    delay a: sample[8];\n    delay b: sample[3];\n    output y: sample;\n    process {\n        let early = tap(a, time);\n        a <- x + early * amount;\n        let late = tap(b, time * 2.0);\n        b <- early - late * 0.25;\n        y = early + late;\n    }\n}\n";

#[test]
fn feedback_rings_match_the_reference_through_events_and_backends() {
    let plan = ring(FEEDBACK);
    assert_eq!(plan.delays.len(), 2);
    // Rings follow everything else in the context and end exactly where the context ends.
    assert_eq!(plan.ring_head_offset(0), 4 * plan.ring_start_word() as u64);
    assert_eq!(plan.ring_head_offset(1), plan.ring_head_offset(0) + 4 * 9);
    assert_eq!(plan.ring_head_offset(1) + 4 * 4, 4 * plan.context_words() as u64);
    let input: Vec<f32> = (0..300).map(|i| ((i * 37 % 101) as f32 - 50.0) / 64.0).collect();
    let mut reference = Evaluator::new(&plan);
    let mut want = Vec::new();
    for (frame, sample) in input.iter().enumerate() {
        if frame == 120 { reference.parameters_mut()[0] = 7.5; }
        if frame == 200 { reference.parameters_mut()[0] = -3.0; }
        want.push(reference.tick(&plan, *sample, 48000.0));
    }
    assert!(want.iter().filter(|value| **value != 0.0).count() > 250);
    for opt in [0u8, 3] {
        let built = artifact::build(&plan, Backend::Llvm, &directory(&format!("feedback-O{opt}")), opt).unwrap();
        for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
            let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
            instance.set_execution_mode(mode);
            let mut got = vec![0.0; input.len()];
            instance.process(&input[..120], &mut got[..120]).unwrap();
            instance.parameters_mut()[0] = 7.5;
            instance.process(&input[120..200], &mut got[120..200]).unwrap();
            instance.parameters_mut()[0] = -3.0;
            instance.process(&input[200..], &mut got[200..]).unwrap();
            for (frame, (got, want)) in got.iter().zip(&want).enumerate() {
                assert_eq!(got.to_bits(), want.to_bits(), "feedback O{opt} {mode:?} frame {frame}");
            }
        }
    }
}

const FIXED: &str = "processor Fixed {\n    input x: sample;\n    delay z: sample[3];\n    output y: sample;\n    process {\n        y = tap(z, 1 + 1);\n        z <- x;\n    }\n}\n";
const PLAIN: &str = "processor Plain {\n    input x: sample;\n    param gain: f32 = 0.5;\n    state last: f32 = 0.0;\n    output y: sample;\n    process {\n        y = x * gain + last;\n        last <- x;\n    }\n}\n";

#[test]
fn the_ring_policy_leaves_every_fixed_plan_unchanged() {
    for source in [FIXED, PLAIN] {
        let program = musicalqlang::compile(source, None).unwrap();
        let fixed = Plan::lower(&program).unwrap();
        let ring = Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap();
        assert!(ring.delays.is_empty());
        assert_eq!(ring.dump(), fixed.dump());
        assert_eq!(module::descriptor(&ring).unwrap(), module::descriptor(&fixed).unwrap());
        assert_eq!(Plan::lower_with_delays(&program, DelayPolicy::Fixed).unwrap().dump(), fixed.dump());
    }
}

#[test]
fn internal_native_ring_factories_match_the_closed_form_and_fixed_lowering_refuses() {
    let case = &I32_SWEEP;
    let source = counting(case.capacity, case.distance);
    let program = musicalqlang::compile(&source, None).unwrap();
    assert!(Plan::lower(&program).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    assert!(compile(&source, None).unwrap_err().contains("unsupported compiler feature: delay lowering"));
    let plan = Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap();
    assert!(plan.values.iter().any(|value| matches!(value.instruction, Instruction::Tap { delay: 0, .. })));
    let generic_native = directory("refused-native");
    let error = artifact::build(&plan, Backend::Native, &generic_native, 3)
        .err().expect("generic Native must refuse a computed mono ring");
    assert!(error.contains("ring delay emission"), "{error}");
    assert!(!generic_native.exists());
    assert!(musicalqcompiler::native::encode(&plan).is_err());
    assert!(musicalqcompiler::native::encode_block(&plan).is_err());
    let scratch = artifact::build_native_ring(&plan, &directory("native-ring")).unwrap();
    let allocated = artifact::build(&plan, Backend::NativeAllocated, &directory("native-allocated-ring"), 3).unwrap();
    for (backend, built) in [("native-ring", scratch), ("native-allocated", allocated)] {
        for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
            let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
            instance.set_execution_mode(mode);
            let label = format!("{backend}-{mode:?}");
            let mut output = vec![f32::NAN; case.ticks];
            let (prefix, suffix) = output.split_at_mut(7);
            instance.process(&[], prefix).unwrap();
            instance.process(&[], suffix).unwrap();
            check(&label, case, &output);
            instance.reset();
            output.fill(f32::NAN);
            instance.process(&[], &mut output).unwrap();
            check(&format!("{label}-after-reset"), case, &output);
        }
    }
    for backend in [Backend::Llvm, Backend::Native] {
        let error = public::build(&program, backend, &directory(&format!("refused-public-{}", backend.name())), 3).err().unwrap();
        assert!(error.contains("delay"), "{error}");
    }
    // A hand-built Plan cannot smuggle a ring past verification.
    let mut bad = plan.clone();
    bad.delays[0].capacity = 0;
    assert!(bad.verify().is_err());
    let mut bad = plan.clone();
    bad.delays.clear();
    assert!(bad.verify().is_err());
    let mut bad = plan.clone();
    bad.delays[0].write = Some(bad.values.len());
    assert!(bad.verify().is_err());
}

const CHORD: &str = "processor Tone {\n    input gate: f32;\n    input pitch: f32;\n    state phase: f32 = 0.0;\n    output y: sample;\n    rest when gate < 0.5;\n    process {\n        let next = phase + pitch / sample_rate;\n        phase <- select(next >= 1.0, next - 1.0, next);\n        y = (phase * 2.0 - 1.0) * 0.25;\n    }\n}\nprocessor Chord {\n    state clock: f32 = 0.0;\n    voices v: Tone[3];\n    output y: sample;\n    process {\n        let t = clock + 400.0 / sample_rate;\n        clock <- select(t >= 1.0, t - 1.0, t);\n        let gate = select(clock < 0.5, 1.0, 0.0);\n        y = v(gate: gate, pitch: [220.0, 277.18, 329.63]);\n    }\n}\n";

#[test]
fn a_rest_clause_may_read_the_parent_values_a_voice_receives() {
    // Language D021: `gate` is the parent's value of this tick, computed from the parent's state.
    let program = musicalqlang::compile(CHORD, None).unwrap();
    let group = &program.voices[0];
    assert_eq!(group.voices.len(), 3);
    assert!(group.voices.iter().all(|voice| voice.rest.is_some()));
    let plan = Plan::lower(&program).unwrap();
    let mut reference = Evaluator::new(&plan);
    let want: Vec<f32> = (0..480).map(|_| reference.tick(&plan, 0.0, 48000.0)).collect();
    // The gate opens and closes every 60 frames at 400 Hz, so the mix both sounds and holds.
    assert!(want.iter().filter(|value| **value != 0.0).count() > 100);
    let built = artifact::build(&plan, Backend::Llvm, &directory("chord-O3"), 3).unwrap();
    let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
    let mut got = vec![0.0; want.len()];
    instance.process(&[], &mut got).unwrap();
    assert_eq!(got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), want.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
}

#[test]
fn a_rest_clause_may_read_a_voice_input_fed_by_the_module_input() {
    // Until CL07 the guard refused this as "rest reads input/delay" (tests/frontend_compatibility.rs listed its
    // twin as invalid). Under D021 the voice input is a parent value: the voice rests on a zero input, adding
    // nothing to the +0.0 sum, and plays `x + 1` otherwise.
    let source = "processor V { input x: f32; output y: f32; rest when x == 0.0; process { y = x + 1.0; } } processor P { input x: f32; voices v: V[1]; output y: f32; process { y = v(x); } }";
    let plan = compile(source, None).unwrap();
    let input = [0.0f32, 1.5, 0.0, -2.0, -0.0, 0.25];
    let want = [0.0f32, 2.5, 0.0, -1.0, 0.0, 1.25];
    let mut reference = Evaluator::new(&plan);
    for (x, want) in input.iter().zip(want) { assert_eq!(reference.tick(&plan, *x, 48000.0).to_bits(), want.to_bits()); }
    for (backend, opt) in [(Backend::Llvm, 0), (Backend::Llvm, 3), (Backend::Native, 3)] {
        let built = artifact::build(&plan, backend, &directory(&format!("rest-input-{}-O{opt}", backend.name())), opt).unwrap();
        let mut instance = unsafe { Instance::load(&built.dll, &plan, 48000.0).unwrap() };
        let mut got = [f32::NAN; 6];
        instance.process(&input, &mut got).unwrap();
        assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits), "{} O{opt}", backend.name());
    }
}

#[test]
fn a_rest_clause_still_may_not_read_another_voice() {
    // Negative control for the boundary: the same program, with the last voice's rest condition rewritten to
    // read the first voice's phase. That node lies inside the group, above the fold's start, and stays refused.
    let mut program = musicalqlang::compile(CHORD, None).unwrap();
    let group = program.voices[0].clone();
    let rest = group.voices[2].rest.unwrap();
    let foreign_slot = group.voices[0].states[0];
    let foreign = program.nodes.iter().position(|node| matches!(node.op, Op::State(slot) if slot == foreign_slot)).unwrap();
    let (a, b) = match program.nodes[rest].op { Op::Binary(_, a, b) => (a, b), ref other => panic!("rest shape {other:?}") };
    assert!(foreign < rest && program.nodes[foreign].ty == Type::F32);
    let constant = if matches!(program.nodes[a].op, Op::Constant(_)) { a } else { b };
    program.nodes[rest].op = Op::Binary("<".into(), foreign, constant);
    program.verify().unwrap();
    let error = Plan::lower(&program).unwrap_err();
    assert!(error.contains("rest reads foreign/child state"), "{error}");
}

#[test]
#[cfg(target_arch = "x86_64")]
fn rooted_literals_use_nearest_even_and_preserve_the_caller_mode() {
    fn read_mode() -> u32 {
        let mut word = 0u32;
        unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut word, options(nostack, preserves_flags)); }
        word
    }

    fn write_mode(word: u32) {
        unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &word, options(nostack, preserves_flags)); }
    }

    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) { write_mode(self.0); }
    }

    let root = directory("rooted-literal-mxcsr");
    fs::create_dir_all(&root).unwrap();
    let local = "processor Root { input x: sample; output y: sample; output z: sample; process { y = x + 0.1; z = x + 1e-40; } }\n";
    let imported = "import \"child.aud\" as Child;\nprocessor Root { input x: sample; output y: sample; output z: sample; node reader: Child.Child; process { y = reader(x); z = x + 1e-40; } }\n";
    let invalid = "processor Root { output y: sample; process { y = 1e-80; } }\n";
    fs::write(root.join("child.aud"), "export processor Child { input x: sample; output y: sample; process { y = x + 0.1; } }\n").unwrap();
    let local_path = root.join("local.aud");
    let import_path = root.join("import.aud");
    let invalid_path = root.join("invalid.aud");
    fs::write(&local_path, local).unwrap();
    fs::write(&import_path, imported).unwrap();
    fs::write(&invalid_path, invalid).unwrap();
    let _restore = Restore(read_mode());
    let callers = [0x1f80, 0x3f80, 0x5f80, 0x7f80, 0x9fc0, 0xffe5];
    for (source, path, selected, diagnostic) in [
            (local, &local_path, None, false),
            (local, &local_path, Some(root.as_path()), false),
            (imported, &import_path, None, false),
            (imported, &import_path, Some(root.as_path()), true),
    ] {
        let compile_selected = |caller| {
            write_mode(caller);
            let plan = if diagnostic {
                musicalqcompiler::compile_diagnostic_file(source, None, path, selected, DelayPolicy::Fixed).unwrap()
            } else {
                musicalqcompiler::compile_file(source, None, path, selected, DelayPolicy::Fixed).unwrap()
            };
            assert_eq!(read_mode(), caller, "{}", path.display());
            plan
        };
        let expected = module::descriptor(&compile_selected(callers[0])).unwrap();
        for caller in callers {
            let plan = compile_selected(caller);
            let words: Vec<_> = plan.values.iter().filter_map(|value| match value.instruction {
                Instruction::Constant(bits) => Some(bits),
                _ => None,
            }).collect();
            assert_eq!(words, [0x3dcccccd, 0x000116c2]);
            assert_eq!(module::descriptor(&plan).unwrap(), expected);
        }
    }
    for caller in callers {
        write_mode(caller);
        let error = musicalqcompiler::compile_diagnostic_file(invalid, None, &invalid_path, Some(&root), DelayPolicy::Fixed).unwrap_err();
        assert_eq!(read_mode(), caller);
        assert_eq!(error.code, "MQC-F0002");
        assert!(error.message.contains("nonzero literal rounds to zero in f32"));
    }
    println!("C506 verified 24 literal pairs and six refused conversions across six caller modes");
}

#[test]
fn imports_resolve_inside_the_source_root_and_importless_sources_are_unchanged() {
    let root = directory("imports");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("parts")).unwrap();
    fs::write(root.join("parts/gain.aud"), "export processor Gain {\n    input x: sample;\n    param level: f32 = 0.25;\n    output y: sample;\n    process {\n        y = x * level;\n    }\n}\n").unwrap();
    let main = "import \"parts/gain.aud\" as Pack;\nprocessor Main {\n    input x: sample;\n    node gain: Pack.Gain;\n    output y: sample;\n    process {\n        y = gain(x) + x;\n    }\n}\n";
    fs::write(root.join("main.aud"), main).unwrap();
    // Without a provider the frontend refuses; the file form resolves beside the source.
    assert!(compile(main, None).unwrap_err().contains("imports require an explicit source provider"));
    let plan = musicalqcompiler::compile_file(main, None, &root.join("main.aud"), None, DelayPolicy::Ring).unwrap();
    let mut reference = Evaluator::new(&plan);
    assert_eq!(reference.tick(&plan, 2.0, 48000.0), 2.5);
    let explicit = musicalqcompiler::compile_file(main, None, &root.join("main.aud"), Some(&root), DelayPolicy::Ring).unwrap();
    assert_eq!(module::descriptor(&explicit).unwrap(), module::descriptor(&plan).unwrap());
    // An import cannot leave the root.
    let narrow = musicalqcompiler::compile_file(main, None, &root.join("main.aud"), Some(&root.join("parts")), DelayPolicy::Ring);
    assert!(narrow.is_err());
    // A missing module is a diagnostic, not a panic, in both forms.
    fs::write(root.join("broken.aud"), "import \"absent.aud\" as Nothing;\nprocessor Broken {\n    output y: sample;\n    process {\n        y = 0.0;\n    }\n}\n").unwrap();
    let broken = fs::read_to_string(root.join("broken.aud")).unwrap();
    assert!(musicalqcompiler::compile_file(&broken, None, &root.join("broken.aud"), None, DelayPolicy::Ring).is_err());
    let diagnostic = musicalqcompiler::compile_diagnostic_file(&broken, None, &root.join("broken.aud"), None, DelayPolicy::Ring).unwrap_err();
    assert_eq!((diagnostic.code, diagnostic.phase), ("MQC-F0002", "frontend"));
    // A source without imports takes the historical path: the same Plan, spans included.
    fs::write(root.join("plain.aud"), PLAIN).unwrap();
    let file = musicalqcompiler::compile_file(PLAIN, None, &root.join("plain.aud"), None, DelayPolicy::Ring).unwrap();
    assert_eq!(file.dump(), compile(PLAIN, None).unwrap().dump());
    assert_eq!(musicalqcompiler::compile_diagnostic_file(PLAIN, None, &root.join("plain.aud"), None, DelayPolicy::Fixed).unwrap().dump(), file.dump());
}

#[test]
fn a_program_beyond_the_value_bound_is_told_which_limit_it_met() {
    let mut program = musicalqlang::compile(PLAIN, None).unwrap();
    let template = program.nodes[0].clone();
    while program.nodes.len() <= MAX_VALUES { program.nodes.push(template.clone()); }
    let error = Plan::lower(&program).unwrap_err();
    assert_eq!(error, format!("invalid compiler Program value/output bound: {} values exceed this compiler's limit of {MAX_VALUES} (the language admits up to {})",
        MAX_VALUES + 1, musicalqlang::ir::MAX_NODES));
    // The malformed-Program message is unchanged.
    let mut malformed = musicalqlang::compile(PLAIN, None).unwrap();
    malformed.outputs[0].node = malformed.nodes.len();
    assert_eq!(Plan::lower(&malformed).unwrap_err(), "invalid compiler Program value/output bound");
}

#[test]
fn an_unknown_unary_operator_is_refused() {
    // The language adds unary operators as new strings (D029 brought "sqrt" and "abs"). The frontend's own
    // `Program::verify` refuses a string it does not know first ("invalid unary operand"), so plan.rs's refusal
    // that names the operator is not reachable from a test; what is checked here is that lowering fails closed.
    // CL18: "sqrt" itself lowers since the pin has D029 (tests/cl18_operators.rs), so the unknown operator here is
    // one the language does not have.
    let mut program = musicalqlang::compile(PLAIN, None).unwrap();
    let node = program.nodes.iter().position(|node| matches!(node.op, Op::Binary(..))).unwrap();
    let operand = match program.nodes[node].op { Op::Binary(_, a, _) => a, _ => unreachable!() };
    program.nodes[node].op = Op::Unary("cbrt".into(), operand);
    assert!(Plan::lower(&program).is_err());
    assert!(Plan::lower_with_delays(&program, DelayPolicy::Ring).is_err());
    // The same node as "sqrt" lowers.
    program.nodes[node].op = Op::Unary("sqrt".into(), operand);
    assert!(Plan::lower(&program).is_ok());
}
