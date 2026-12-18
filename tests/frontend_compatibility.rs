use musicalqcompiler::{artifact::{self, Backend}, compile,
    host::{ExecutionMode, Instance, ParameterEvent, ProcessError}, module, native,
    plan::{Instruction, Plan, ScalarType}, reference::Evaluator};
use std::path::{Path, PathBuf};

#[path = "fixtures/frontend_held_out_data.rs"]
mod held_out;

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const FUNCTIONS: [&str; 6] = ["sin", "tan", "tanh", "exp", "sin2pi", "exp2"];
const FIXED_MODE: u32 = 0x9fc0;
struct Variant { name: String, instance: Instance }
fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C009"))
        .join("frontend-compatibility").join(name)
}
fn artifacts(plan: &Plan, name: &str) -> Vec<(String, artifact::Artifact)> {
    [(Backend::Native, 3), (Backend::NativeAllocated, 3), (Backend::Llvm, 0), (Backend::Llvm, 3)].into_iter().map(|(backend, opt)| {
        let label = format!("{}-o{opt}", backend.name());
        let result = artifact::build(plan, backend, &directory(&format!("{name}-{label}")), opt).unwrap(); (label, result)
    }).collect()
}
fn variants(plan: &Plan, name: &str) -> Vec<Variant> {
    let mut result = Vec::new();
    for (label, artifact) in artifacts(plan, name) { for execution in [ExecutionMode::Tick, ExecutionMode::Block] {
        let mut instance = unsafe { Instance::load(&artifact.dll, plan, 48000.0).unwrap() }; instance.set_execution_mode(execution);
        result.push(Variant { name: format!("{label}-{execution:?}"), instance });
    }} result
}
fn mxcsr() -> u32 { let mut value = 0; unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut value, options(nostack, preserves_flags)); } value }
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack)); }
struct CallerMode(u32);
impl CallerMode { fn install(mode: u32) -> Self { let old = mxcsr(); unsafe { set_mxcsr(mode); } Self(old) } }
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }
fn process(variant: &mut Variant, input: &[f32], output: &mut [f32], events: &[ParameterEvent], mode: u32) {
    let guard = CallerMode::install(mode); let result = variant.instance.process_events(input, output, events);
    let restored = mxcsr(); drop(guard); assert_eq!(restored, mode, "{} caller mode", variant.name); result.unwrap();
}
fn nan(word: u32) -> bool { word & 0x7fffffff > 0x7f800000 }
fn equal(actual: u32, expected: u32, context: &str) {
    assert!(actual == expected || (nan(actual) && nan(expected)), "{context}: {actual:08x} != {expected:08x}");
}
fn equal_words(actual: &[f32], expected: &[u32], context: &str) {
    assert_eq!(actual.len(), expected.len());
    for (index, (a, b)) in actual.iter().zip(expected).enumerate() { equal(a.to_bits(), *b, &format!("{context} frame {index}")); }
}

// Each primitive issues one scalar SSE instruction. This oracle is a handwritten
// transcription of the announced language source definitions, not a Plan walker
// or a call into the upstream implementation, reference evaluator or libm.
#[inline(never)]
fn a(mut x: f32, y: f32) -> f32 { unsafe { std::arch::asm!("addss {x}, {y}", x=inout(xmm_reg)x, y=in(xmm_reg)y, options(nostack)); } x }
#[inline(never)]
fn s(mut x: f32, y: f32) -> f32 { unsafe { std::arch::asm!("subss {x}, {y}", x=inout(xmm_reg)x, y=in(xmm_reg)y, options(nostack)); } x }
#[inline(never)]
fn m(mut x: f32, y: f32) -> f32 { unsafe { std::arch::asm!("mulss {x}, {y}", x=inout(xmm_reg)x, y=in(xmm_reg)y, options(nostack)); } x }
#[inline(never)]
fn d(mut x: f32, y: f32) -> f32 { unsafe { std::arch::asm!("divss {x}, {y}", x=inout(xmm_reg)x, y=in(xmm_reg)y, options(nostack)); } x }
fn n(x: f32) -> f32 { f32::from_bits(x.to_bits() ^ 0x80000000) }
#[inline(never)]
fn lt(mut x: f32, y: f32) -> bool { unsafe { std::arch::asm!("cmpss {x}, {y}, 1", x=inout(xmm_reg)x, y=in(xmm_reg)y, options(nostack)); } x.to_bits() != 0 }
#[inline(never)]
fn eq(mut x: f32, y: f32) -> bool { unsafe { std::arch::asm!("cmpss {x}, {y}, 0", x=inout(xmm_reg)x, y=in(xmm_reg)y, options(nostack)); } x.to_bits() != 0 }
#[inline(never)]
fn ge(x: f32, mut y: f32) -> bool { unsafe { std::arch::asm!("cmpss {y}, {x}, 2", y=inout(xmm_reg)y, x=in(xmm_reg)x, options(nostack)); } y.to_bits() != 0 }
fn choose(condition: bool, yes: f32, no: f32) -> f32 { if condition { yes } else { no } }

fn oracle_sin(x: f32) -> f32 {
    let k = s(a(m(x, 0.31830987), 12582912.0), 12582912.0);
    let r = s(s(s(x, m(k, 3.140625)), m(k, 0.00096702576)), m(k, 6.2783295e-7));
    let half = m(k, 0.5); let odd = !eq(half, s(a(half, 12582912.0), 12582912.0));
    let z = m(r, r);
    let poly = a(-0.1666666, m(z, a(0.0083330665, m(z, a(-0.00019809595, m(z, 2.6057617e-6))))));
    let v = a(r, m(m(r, z), poly));
    let y = choose(eq(x, 0.0), r, choose(odd, n(v), v));
    choose(lt(x, -65536.0), -0.0, choose(lt(65536.0, x), 0.0, y))
}
fn oracle_sin2pi(x: f32) -> f32 {
    let k = s(a(x, 12582912.0), 12582912.0); let c = s(x, k);
    let r = s(c, s(a(c, 12582912.0), 12582912.0));
    let p = s(0.5, r); let q = s(-0.5, r); let b = choose(lt(p, r), p, choose(lt(r, q), q, r));
    let z = m(b, b);
    let poly = a(-2.082313e-7, m(z, a(-41.34168, m(z, a(81.602234, m(z, a(-76.57499, m(z, 39.710907))))))));
    let v = a(m(b, 6.2831855), m(b, poly));
    choose(eq(v, n(v)), m(x, 0.0), v)
}
fn oracle_tan(x: f32) -> f32 {
    let k = s(a(m(x, 0.63661975), 12582912.0), 12582912.0);
    let r = s(s(s(s(x, m(k, 1.5703125)), m(k, 0.0004825592)), m(k, 1.2665987e-6)), m(k, 9.920936e-10));
    let half = m(k, 0.5); let odd = !eq(half, s(a(half, 12582912.0), 12582912.0)); let z = m(r, r);
    let poly = a(0.3333335, m(z, a(0.13332662, m(z, a(0.054060068, m(z, a(0.02128139,
        m(z, a(0.010837934, m(z, a(8.678115e-5, m(z, 0.004377666))))))))))));
    let t = a(r, m(m(r, z), poly)); let y = d(choose(odd, -1.0, t), choose(odd, t, 1.0));
    choose(lt(x, -65536.0), -0.0, choose(lt(65536.0, x), 0.0, y))
}
fn oracle_tanh(x: f32) -> f32 {
    let z = m(m(x, x), 0.25);
    let top = a(-0.3333333, m(z, a(-0.020994773, m(z, a(-0.00022395713, m(z, -1.16092895e-8))))));
    let bottom = a(1.0, m(z, a(0.46298426, m(z, a(0.023960868, m(z, 0.00023345958))))));
    let xz = m(x, z); let middle = a(x, m(xz, d(top, bottom))); let w = m(m(middle, middle), 0.25);
    let v = s(middle, m(middle, d(w, a(w, 1.0))));
    let y = choose(eq(x, 0.0), xz, v);
    choose(lt(x, -9.010913), -1.0, choose(lt(9.010913, x), 1.0, y))
}
fn power_scale(k: f32, p: f32) -> f32 {
    let negative = lt(k, 0.0); let mut remaining = choose(negative, n(k), k); let mut factor = 1.0;
    for (threshold, multiplier) in [(64.0, 1.8446744e19), (32.0, 4.2949673e9), (16.0, 65536.0),
        (8.0, 256.0), (4.0, 16.0), (2.0, 4.0), (1.0, 2.0)] {
        let active = ge(remaining, threshold); remaining = choose(active, s(remaining, threshold), remaining);
        factor = choose(active, m(factor, multiplier), factor);
    }
    let y = choose(negative, d(p, factor), m(p, factor)); choose(ge(remaining, 1.0), m(y, 2.0), y)
}
fn oracle_exp(x: f32) -> f32 {
    let low = choose(lt(x, -88.0), -88.0, x); let bounded = choose(lt(88.72283, low), 88.72283, low);
    let k = s(a(m(bounded, 1.442695), 12582912.0), 12582912.0);
    let r = s(s(bounded, m(k, 0.69314575)), m(k, 1.4286068e-6));
    let q = a(0.49999994, m(r, a(0.16666521, m(r, a(0.04166839, m(r, a(0.008368712, m(r, 0.0013814608))))))));
    let p = a(a(m(q, m(r, r)), r), 1.0); let e = power_scale(k, p);
    choose(lt(88.72283, x), a(e, e), e)
}
fn oracle_exp2(x: f32) -> f32 {
    let low = choose(lt(x, -127.0), -127.0, x); let bounded = choose(lt(127.99999, low), 127.99999, low);
    let k = s(a(bounded, 12582912.0), 12582912.0); let r = s(bounded, k);
    let p = a(1.0, m(r, a(0.6931472, m(r, a(0.24022648, m(r, a(0.055503324, m(r,
        a(0.009618437, m(r, a(0.0013398877, m(r, 0.0001535336))))))))))));
    let e = power_scale(k, p); choose(lt(127.99999, x), a(e, e), e)
}
fn oracle(function: usize, word: u32) -> u32 {
    let _guard = CallerMode::install(FIXED_MODE); let x = f32::from_bits(word);
    [oracle_sin, oracle_tan, oracle_tanh, oracle_exp, oracle_sin2pi, oracle_exp2][function](x).to_bits()
}
fn edge_words() -> Vec<u32> {
    let mut words = vec![0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff, 0x00800000, 0x80800000,
        0x7f7fffff, 0xff7fffff, 0x7f800000, 0xff800000, 0x7fc00001, 0xffc12345, 0x7f800001, 0xff812345];
    for value in [0.25f32, 0.5, 1.0, 1.5707964, 3.1415927, 6.2831855, 9.010913, 64.0, 65536.0,
        88.72283, 88.0, 87.33655, 126.0, 127.0, 127.99999, 128.0, 4194304.0, 12582912.0] {
        let word = value.to_bits(); for neighbor in [word - 1, word, word + 1] { words.extend([neighbor, neighbor ^ 0x80000000]); }
    }
    let mut seed = 0xc0093141u32;
    for _ in 0..192 { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; words.push(seed); }
    words
}

#[test]
fn independent_math_oracle_has_analytical_lattice_special_values_and_fault_witnesses() {
    for x in [0.0f32, -0.0, 0.5, -0.5, 1.0, -1.0, 4194304.0, -4194304.0] { assert_eq!(oracle(4, x.to_bits()), x.to_bits() & 0x80000000); }
    for (x, expected) in [(0.25f32, 0x3f800000), (0.75, 0xbf800000), (-0.25, 0xbf800000), (-0.75, 0x3f800000)] {
        assert_eq!(oracle(4, x.to_bits()), expected);
    }
    for exponent in -126..=127 { assert_eq!(oracle(5, (exponent as f32).to_bits()), ((exponent + 127) as u32) << 23); }
    for word in [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff] {
        for function in [0, 1, 2, 4] { assert_eq!(oracle(function, word), word & 0x80000000); }
        for function in [3, 5] { assert_eq!(oracle(function, word), 0x3f800000); }
    }
    for word in [0x7f800001, 0xffc12345] { for function in 0..6 { assert!(nan(oracle(function, word))); } }
    assert_eq!(oracle(0, 0x7f800000), 0); assert_eq!(oracle(1, 0xff800000), 0x80000000);
    assert_eq!(oracle(2, 0x7f800000), 0x3f800000); assert_eq!(oracle(2, 0xff800000), 0xbf800000);
    assert_eq!(oracle(3, 0xff800000), 0); assert_eq!(oracle(5, 0x7f800000), 0x7f800000);
    assert!(nan(oracle(4, 0x7f800000))); assert_eq!(oracle(5, (-126.00001f32).to_bits()), 0);
    let _guard = CallerMode::install(FIXED_MODE);
    assert_eq!(a(a(a(0.0, 100000000.0), -100000000.0), 1.0).to_bits(), 0x3f800000);
    assert_ne!(a(100000000.0, a(-100000000.0, 1.0)).to_bits(), 0x3f800000);
    assert_eq!(a(0.0, -0.0).to_bits(), 0); assert_ne!((-0.0f32).to_bits(), 0);
}

#[test]
fn six_source_defined_builtins_match_bounded_edge_and_deterministic_words_in_real_modules() {
    let words = edge_words(); let input: Vec<_> = words.iter().copied().map(f32::from_bits).collect();
    for (function, name) in FUNCTIONS.iter().enumerate() {
        let source = format!("processor Builtin {{ input x: f32; output y: f32; process {{ y = {name}(x); }} }}");
        let plan = compile(&source, None).unwrap(); let expected: Vec<_> = words.iter().map(|word| oracle(function, *word)).collect();
        assert!(!plan.values.is_empty() && plan.values.len() <= 128);
        for mode in MODES {
            let mut reference = Evaluator::new(&plan); let guard = CallerMode::install(mode);
            for (frame, x) in input.iter().enumerate() { equal(reference.tick(&plan, *x, 48000.0).to_bits(), expected[frame], name); assert_eq!(mxcsr(), mode); }
            drop(guard);
        }
        for variant in &mut variants(&plan, &format!("math-{name}")) { for mode in MODES {
            variant.instance.reprepare(48000.0, words.len()).unwrap(); let mut output = vec![0.0; words.len()];
            process(variant, &input, &mut output, &[], mode); equal_words(&output, &expected, &variant.name);
            variant.instance.reprepare(96000.0, words.len()).unwrap(); let mut start = 0;
            for frames in [0, 1, 7, 31, 127, words.len() - 166] {
                let end = start + frames; process(variant, &input[start..end], &mut output[start..end], &[], mode); start = end;
            }
            assert_eq!(start, words.len()); equal_words(&output, &expected, &variant.name);
        }}
    }
}

#[test]
fn builtin_constant_calls_are_isolated_from_global_names_and_keep_defined_rounding() {
    let source = "const z: f32 = 123.0; const n: f32 = 3.0; fn add_global(x: f32) -> f32 { return x + n; }
        fn wrapper(x: f32) -> f32 { let e = exp2(x); return add_global(e); }
        processor Constants { state a: f32 = 0.0; state b: f32 = 0.0; state c: f32 = 0.0; state d: f32 = 0.0;
        state e: f32 = 0.0; state f: f32 = 0.0; output y: f32; process {
        a <- sin(-0.0); b <- tan(0.5); c <- tanh(-1.0); d <- exp(0.5); e <- sin2pi(0.25); f <- wrapper(-3.0); y = sin2pi(0.25); } }";
    let plan = compile(source, None).unwrap();
    let mut expected: Vec<_> = [(-0.0f32).to_bits(), 0.5f32.to_bits(), (-1.0f32).to_bits(), 0.5f32.to_bits(),
        0.25f32.to_bits(), (-3.0f32).to_bits()].into_iter().enumerate().map(|(i, x)| oracle(i, x)).collect();
    assert_eq!(expected[5], 0x3e000000); expected[5] = 0x40480000;
    for variant in &mut variants(&plan, "constant-math") { for mode in MODES {
        variant.instance.reprepare(48000.0, 16).unwrap(); let mut output = [0.0; 16]; process(variant, &[], &mut output, &[], mode);
        assert!(output.iter().all(|word| word.to_bits() == 0x3f800000)); assert_eq!(variant.instance.state(), expected);
    }}
}

fn parameter_at(initial: &[u32], events: &[ParameterEvent], frame: usize) -> Vec<u32> {
    let mut words = initial.to_vec(); for event in events { if event.offset as usize <= frame { words[event.parameter as usize] = event.value.to_bits(); } } words
}
fn local_events(events: &[ParameterEvent], start: usize, end: usize) -> Vec<ParameterEvent> {
    events.iter().filter(|event| (start..end).contains(&(event.offset as usize)))
        .map(|event| ParameterEvent { offset: event.offset - start as u32, ..*event }).collect()
}
fn event(offset: u32, parameter: u32, word: u32) -> ParameterEvent { ParameterEvent { offset, parameter, value: f32::from_bits(word) } }
fn fold_source(count: usize) -> String {
    format!("processor FoldVoice {{ note value: f32 = 0.0; note asleep: f32 = 0.0; state n: i32 = 0;
        state seen: f32 = 0.0; state gate: bool = false; output y: f32; rest when asleep != 0.0;
        process {{ y = value; n <- n + 1; seen <- value; gate <- value != 0.0; }} }}
        processor Fold {{ voices v: FoldVoice[{count}]; output y: f32; process {{ y = v(); }} }}")
}

#[test]
fn four_five_and_eight_voice_groups_keep_ordered_fold_rest_and_exact_transport() {
    for count in [4, 5, 8] {
        let plan = compile(&fold_source(count), None).unwrap(); assert_eq!(plan.parameter_initial.len(), count * 2);
        assert_eq!(plan.state_initial.len(), count * 3);
        let report = native::allocation_report(&plan).unwrap(); assert!(report.peak_live_values > report.value_registers);
        let cases: Vec<Vec<(u32, u32)>> = vec![
            (0..count).map(|i| ([100000000.0f32, -100000000.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0][i].to_bits(), 0)).collect(),
            (0..count).map(|i| (if i == 0 { 0x80000000 } else { 0x7fc12345 }, if i == 0 { 0 } else { 0x3f800000 })).collect(),
            (0..count).map(|i| (if i == 0 { 0x80000001 } else { 0x7f800001 }, if i == 0 { 0x3f800000 } else { 0x3f800000 })).collect(),
            (0..count).map(|i| (if i & 1 == 0 { 0x3e800000 } else { 0xbe000000 }, 0)).collect(),
        ];
        for variant in &mut variants(&plan, &format!("fold-{count}")) { for mode in MODES { for (case, notes) in cases.iter().enumerate() {
            variant.instance.reprepare(48000.0, 7).unwrap(); let mut parameters = Vec::new();
            for (i, &(value, asleep)) in notes.iter().enumerate() { parameters.push(event(0, (i * 2) as u32, value)); parameters.push(event(0, (i * 2 + 1) as u32, asleep)); }
            let mut output = [0.0; 7]; process(variant, &[], &mut output, &parameters, mode);
            let guard = CallerMode::install(FIXED_MODE); let mut sum = 0.0;
            for &(value, asleep) in notes { if eq(f32::from_bits(asleep), 0.0) { sum = a(sum, f32::from_bits(value)); } } drop(guard);
            if case == 0 { assert_eq!(sum.to_bits(), 0x3f800000); } if case == 1 || case == 2 { assert_eq!(sum.to_bits(), 0); }
            equal_words(&output, &[sum.to_bits(); 7], &variant.name);
            for (i, &(value, asleep)) in notes.iter().enumerate() {
                let guard = CallerMode::install(FIXED_MODE); let resting = !eq(f32::from_bits(asleep), 0.0); let gate = !eq(f32::from_bits(value), 0.0); drop(guard);
                let expected = if resting { [0, 0, 0] } else { [7, value, u32::from(gate)] };
                assert_eq!(&variant.instance.state()[i * 3..i * 3 + 3], &expected, "{} voice {i}", variant.name);
            }
            assert_eq!(variant.instance.parameters().iter().map(|value| value.to_bits()).collect::<Vec<_>>(), notes.iter().flat_map(|&(value, asleep)| [value, asleep]).collect::<Vec<_>>());
        }}}
    }
    composed_voice_child_matches_start_tick_rest_and_common_parent_state();
}

fn composed_voice_child_matches_start_tick_rest_and_common_parent_state() {
    let source = "processor MemoryChild { input x: f32; param scale: f32 = 0.5; state memory: f32 = -0.0;
        state unwritten: i32 = 7; output y: f32; process { y = memory + x * scale; memory <- x; } }
        processor NestedVoice { input x: f32; note on: f32 = 0.0; state count: i32 = 0; state flip: bool = true;
        node child: MemoryChild; output y: f32; rest when on == 0.0 && count >= 2;
        process { y = child(x); count <- count + 1; flip <- !flip; } }
        processor Wrap { input x: f32; state parent: f32 = 0.25; voices bank: NestedVoice[2]; output y: f32;
        process { let mixed = x + parent; y = bank(mixed); parent <- parent * 0.5; } }
        processor Composed { input x: f32; node wrap: Wrap; output y: f32; process { y = wrap(x); } }";
    let plan = compile(source, None).unwrap(); assert_eq!(plan.parameter_initial, [0, 0, 0x3f000000]);
    assert_eq!(plan.state_initial, [0x3e800000, 0, 1, 0x80000000, 7, 0, 1, 0x80000000, 7]);
    let input: Vec<_> = [0.5f32, -0.25, 0.0, 0.125].into_iter().cycle().take(16).collect();
    let events = [event(5, 0, 0x3f800000), event(6, 1, 0x3f800000), event(7, 2, 0x3e800000), event(11, 0, 0)];
    let guard = CallerMode::install(FIXED_MODE); let mut state = plan.state_initial.clone(); let mut expected = Vec::new(); let mut states = Vec::new();
    for frame in 0..16 {
        let params = parameter_at(&plan.parameter_initial, &events, frame); let mixed = a(input[frame], f32::from_bits(state[0]));
        let mut sum = 0.0; let mut next = state.clone(); next[0] = m(f32::from_bits(state[0]), 0.5).to_bits();
        for voice in 0..2 { let slot = 1 + voice * 4;
            if eq(f32::from_bits(params[voice]), 0.0) && state[slot] as i32 >= 2 { continue; }
            sum = a(sum, a(f32::from_bits(state[slot + 2]), m(mixed, f32::from_bits(params[2]))));
            next[slot] = (state[slot] as i32).wrapping_add(1) as u32; next[slot + 1] = 1 - state[slot + 1]; next[slot + 2] = mixed.to_bits();
        }
        expected.push(sum.to_bits()); states.push(next.clone()); state = next;
    }
    drop(guard); assert_eq!(&states[2][1..], &states[1][1..]); assert_eq!(expected[2], 0);
    for variant in &mut variants(&plan, "composed-voice-child") { for mode in MODES {
        variant.instance.reprepare(48000.0, 16).unwrap(); let mut output = [0.0; 16];
        process(variant, &input, &mut output, &events, mode); equal_words(&output, &expected, &variant.name); assert_eq!(variant.instance.state(), &states[15]);
        variant.instance.reprepare(48000.0, 16).unwrap(); let mut start = 0;
        for frames in [0, 1, 2, 5, 8] { let end = start + frames; let before = variant.instance.state().to_vec();
            process(variant, &input[start..end], &mut output[start..end], &local_events(&events, start, end), mode);
            if frames == 0 { assert_eq!(variant.instance.state(), before); } else { assert_eq!(variant.instance.state(), &states[end - 1]); }
            start = end;
        }
        equal_words(&output, &expected, &variant.name);
    }}
}

fn music_events() -> Vec<ParameterEvent> {
    vec![event(0, 16, 0x3f800000), event(7, 1, 0x3f800000), event(15, 0, 0x40000000),
        event(15, 3, 0x3e000000), event(23, 7, 0x80000001), event(31, 16, 0x3f000000),
        event(31, 16, 0x3e800000), event(47, 4, 0x7f800001), event(63, 5, 0x7f800001),
        event(79, 4, 0x40400000), event(79, 5, 0x40400000), event(95, 4, 0x40800000),
        event(111, 15, 0xbf000000)]
}
fn music_trace(plan: &Plan, events: &[ParameterEvent], frames: usize, sample_rate: f32) -> (Vec<u32>, Vec<Vec<u32>>) {
    let _guard = CallerMode::install(FIXED_MODE); let mut state = plan.state_initial.clone(); let mut outputs = Vec::new(); let mut states = Vec::new();
    for frame in 0..frames {
        let parameters = parameter_at(&plan.parameter_initial, events, frame); let mut sum = 0.0; let mut next = state.clone();
        for voice in 0..4 {
            let p = voice * 4; let at = voice * 4; let on = f32::from_bits(parameters[p]); let off = f32::from_bits(parameters[p + 1]);
            if eq(on, off) { continue; }
            let phase = f32::from_bits(state[at]); let signal = oracle_sin2pi(phase);
            sum = a(sum, m(m(signal, f32::from_bits(parameters[p + 3])), f32::from_bits(parameters[16])));
            let advanced = a(phase, d(f32::from_bits(parameters[p + 2]), sample_rate));
            next[at] = choose(ge(advanced, 1.0), s(advanced, 1.0), advanced).to_bits();
            next[at + 1] = (state[at + 1] as i32).wrapping_add(1) as u32; next[at + 2] = parameters[p]; next[at + 3] = u32::from(!eq(on, off));
        }
        outputs.push(sum.to_bits()); states.push(next.clone()); state = next;
    }
    (outputs, states)
}
fn state_equal(actual: &[u32], expected: &[u32], context: &str) {
    assert_eq!(actual.len(), expected.len());
    for (i, (a, b)) in actual.iter().zip(expected).enumerate() {
        if i % 4 == 0 { equal(*a, *b, context); } else { assert_eq!(a, b, "{context} raw slot {i}"); }
    }
}

#[test]
fn math_voice_events_rest_mixed_state_and_partitions_match_independent_tick_trace() {
    let plan = compile(include_str!("../examples/math_voice.aud"), None).unwrap();
    assert_eq!(plan.parameter_initial.len(), 17); assert_eq!(plan.state_initial.len(), 16);
    assert_eq!(plan.persistent_types().unwrap(), [ScalarType::F32, ScalarType::I32, ScalarType::F32, ScalarType::Bool].repeat(4));
    let events = music_events();
    for variant in &mut variants(&plan, "math-voice") { for mode in MODES { for rate in [48000.0, 96000.0] {
        let (expected, states) = music_trace(&plan, &events, 127, rate);
        if rate == 48000.0 { assert_eq!(&expected[..7], &[0, 0x3f000000, 0, 0xbf000000, 0, 0x3f000000, 0]); }
        assert_eq!(states[7][1], states[6][1]); assert_eq!(states[14][1], states[6][1]); assert_ne!(states[15][1], states[14][1]);
        variant.instance.reprepare(rate, 127).unwrap(); let mut output = vec![0.0; 127]; process(variant, &[], &mut output, &events, mode);
        equal_words(&output, &expected, &variant.name); state_equal(variant.instance.state(), &states[126], &variant.name);
        variant.instance.reprepare(rate, 127).unwrap(); let mut start = 0;
        for frames in [0, 1, 7, 15, 24, 32, 48] {
            let end = start + frames; let before = variant.instance.state().to_vec(); let local = local_events(&events, start, end);
            process(variant, &[], &mut output[start..end], &local, mode);
            if frames == 0 { assert_eq!(variant.instance.state(), before); } else {
                state_equal(variant.instance.state(), &states[end - 1], &variant.name);
                assert_eq!(variant.instance.parameters().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), parameter_at(&plan.parameter_initial, &events, end - 1));
            }
            start = end;
        }
        assert_eq!(start, 127); equal_words(&output, &expected, &variant.name);
        variant.instance.reprepare(rate, 127).unwrap();
        for frame in 0..127 {
            process(variant, &[], &mut output[frame..frame + 1], &local_events(&events, frame, frame + 1), mode);
            equal(output[frame].to_bits(), expected[frame], &variant.name); state_equal(variant.instance.state(), &states[frame], &variant.name);
        }
        let mut reference = Evaluator::new(&plan);
        for frame in 0..127 {
            for (value, word) in reference.parameters_mut().iter_mut().zip(parameter_at(&plan.parameter_initial, &events, frame)) { *value = f32::from_bits(word); }
            let guard = CallerMode::install(mode); let actual = reference.tick(&plan, 0.0, rate); assert_eq!(mxcsr(), mode); drop(guard);
            equal(actual.to_bits(), expected[frame], "reference music");
            state_equal(&reference.state().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), &states[frame], "reference music");
        }
    }}}
}

#[test]
fn math_voice_lifecycle_rejects_invalid_events_and_preserves_parameters_on_reset() {
    let plan = compile(include_str!("../examples/math_voice.aud"), None).unwrap();
    for variant in &mut variants(&plan, "voice-lifecycle") { for mode in MODES {
        variant.instance.reprepare(48000.0, 16).unwrap(); let mut output = [0.0; 8];
        process(variant, &[], &mut output, &[event(0, 16, 0x3e800000)], mode);
        let state = variant.instance.state().to_vec(); let params: Vec<_> = variant.instance.parameters().iter().map(|v| v.to_bits()).collect();
        for invalid in [vec![event(8, 0, 0)], vec![event(0, 17, 0)], vec![event(3, 0, 0), event(2, 0, 0)]] {
            let guard = CallerMode::install(mode); let result = variant.instance.process_events(&[], &mut output, &invalid);
            assert_eq!(mxcsr(), mode); drop(guard); assert_eq!(result, Err(ProcessError::InvalidEvents));
            assert_eq!(variant.instance.state(), state); assert_eq!(variant.instance.parameters().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), params);
        }
        variant.instance.reset(); assert_eq!(variant.instance.state(), plan.state_initial);
        assert_eq!(variant.instance.parameters().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), params);
        let (expected, states) = music_trace(&plan, &[event(0, 16, 0x3e800000)], 8, 48000.0);
        process(variant, &[], &mut output, &[], mode); equal_words(&output, &expected, &variant.name); state_equal(variant.instance.state(), &states[7], &variant.name);
        variant.instance.reprepare(96000.0, 8).unwrap(); assert_eq!(variant.instance.state(), plan.state_initial);
        assert_eq!(variant.instance.parameters().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), plan.parameter_initial);
        let (expected, states) = music_trace(&plan, &[], 8, 96000.0);
        let mut in_place = [0.0; 8]; let guard = CallerMode::install(mode); variant.instance.process_in_place(&mut in_place, &[]).unwrap();
        assert_eq!(mxcsr(), mode); drop(guard); equal_words(&in_place, &expected, &variant.name); state_equal(variant.instance.state(), &states[7], &variant.name);
    }}
}

#[test]
fn builtin_and_voice_type_boundaries_and_metadata_are_verified() {
    for name in FUNCTIONS { for argument in ["1", "true", "1.0, 2.0", ""] {
        let source = format!("processor Bad {{ output y: f32; process {{ y = {name}({argument}); }} }}"); assert!(compile(&source, None).is_err());
    }}
    for source in [
        "fn sin(x: f32) -> f32 { return x; } processor Bad { output y: f32; process { y = 0.0; } }",
        "processor V { note gate: bool = false; output y: f32; process { y = 0.0; } } processor P { voices v: V[1]; output y: f32; process { y = v(); } }",
        "processor V { output y: f32; rest when 1.0; process { y = 0.0; } } processor P { voices v: V[1]; output y: f32; process { y = v(); } }",
        // Claude, 2026-11-11 (CL07): the source that stood here, a rest clause reading a voice input fed from the
        // module input, is valid under language D021 and is now admitted. It moved to
        // tests/cl07_ring_delay.rs::a_rest_clause_may_read_a_voice_input_fed_by_the_module_input, which checks its sound.
        "processor V { note x: f32 = 0.0; output y: f32; process { y = x; } }",
        "processor V { output y: f32; process { y = 0.0; } } processor P { voices v: V[0]; output y: f32; process { y = v(); } }",
        "processor V { output y: f32; process { y = 0.0; } } processor P { voices v: V[129]; output y: f32; process { y = v(); } }",
        "processor V { output y: f32; process { y = 0.0; } } processor Q { voices inner: V[1]; output y: f32; process { y = inner(); } } processor P { voices outer: Q[1]; output y: f32; process { y = outer(); } }",
    ] { assert!(compile(source, None).is_err(), "invalid source admitted: {source}"); }
    let plan = compile(include_str!("../examples/math_voice.aud"), None).unwrap();
    assert_eq!(module::identity_version(&plan), 3);
    verify_voice_metadata_mutations(&plan);
}

fn verify_voice_metadata_mutations(plan: &Plan) {
    use musicalqlang::ir::{Op, Value};
    let source = include_str!("../examples/math_voice.aud"); let program = musicalqlang::compile(source, None).unwrap();
    program.verify().unwrap(); Plan::lower(&program).unwrap();
    assert_eq!(program.voices.len(), 1); assert_eq!(program.voices[0].voices.len(), 4);
    assert_eq!(program.voices[0].notes, vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7], vec![8, 9, 10, 11], vec![12, 13, 14, 15]]);
    assert_eq!(program.voices[0].shared, [16]);
    let mut mutations = Vec::new();
    let mut changed = program.clone(); changed.voices[0].notes[0][1] = changed.voices[0].notes[0][0]; mutations.push(("duplicate note", changed));
    let mut changed = program.clone(); for notes in &mut changed.voices[0].notes { notes.pop(); } mutations.push(("omitted notes", changed));
    let mut changed = program.clone(); changed.voices[0].shared.clear(); mutations.push(("omitted shared", changed));
    let mut changed = program.clone(); changed.voices[0].shared.push(16); mutations.push(("duplicate shared", changed));
    let mut changed = program.clone(); changed.voices[0].voices[0].states.pop(); mutations.push(("omitted state", changed));
    let mut changed = program.clone(); let first = changed.voices[0].voices[0].states[0]; changed.voices[0].voices[0].states.push(first); mutations.push(("duplicate state", changed));
    let mut changed = program.clone(); changed.voices[0].voices[1] = changed.voices[0].voices[0].clone(); changed.voices[0].notes[1] = changed.voices[0].notes[0].clone();
    mutations.push(("reused voice owner", changed));
    let mut changed = program.clone(); let old = changed.voices[0].voices[0].owner.clone(); let renamed = format!("{}[99]", changed.voices[0].name);
    changed.voices[0].voices[0].owner = renamed.clone();
    for slot in changed.states.iter_mut().chain(&mut changed.params) {
        if slot.owner == old || slot.owner.starts_with(&format!("{old}.")) {
            slot.owner = slot.owner.replacen(&old, &renamed, 1); slot.name = slot.name.replacen(&old, &renamed, 1);
        }
    }
    for node in &mut changed.nodes { if let Some(owner) = &mut node.owner {
        if *owner == old || owner.starts_with(&format!("{old}.")) { *owner = owner.replacen(&old, &renamed, 1); }
    }}
    for write in &mut changed.writes {
        if write.owner == old || write.owner.starts_with(&format!("{old}.")) { write.owner = write.owner.replacen(&old, &renamed, 1); }
    }
    mutations.push(("renamed noncanonical member", changed));
    let mut changed = program.clone(); let mut orphan = changed.states[0].clone(); orphan.owner = format!("{}[99]", changed.voices[0].name);
    orphan.name = format!("{}.orphan", orphan.owner); changed.states.push(orphan); mutations.push(("orphan indexed state", changed));
    let mut changed = program.clone(); let mut orphan = changed.params[0].clone(); orphan.owner = format!("{}[99]", changed.voices[0].name);
    orphan.name = format!("{}.orphan", orphan.owner); changed.params.push(orphan); mutations.push(("orphan indexed note", changed));
    let mut changed = program.clone(); changed.voices[0].sums[0] = changed.voices[0].voices[0].outputs[0]; mutations.push(("wrong sum", changed));
    let mut changed = program.clone(); let sum = changed.voices[0].sums[0];
    if let Op::Select(_, _, added) = changed.nodes[sum].op { if let Op::Binary(_, left, right) = &mut changed.nodes[added].op { std::mem::swap(left, right); } } else { panic!("resting voice expected gated sum"); }
    mutations.push(("reversed fold", changed));
    let mut changed = program.clone(); let sum = changed.voices[0].sums[0];
    if let Op::Select(_, yes, no) = &mut changed.nodes[sum].op { std::mem::swap(yes, no); } mutations.push(("reversed rest sum", changed));
    let mut changed = program.clone(); let rest = changed.voices[0].voices[0].rest.unwrap();
    let parameter = match changed.nodes[rest].op { Op::Binary(_, parameter, _) => parameter, _ => panic!("rest compare expected") };
    changed.nodes[parameter].op = Op::Parameter(4);
    changed.nodes[parameter].owner = Some(changed.params[4].owner.clone());
    mutations.push(("foreign rest notes", changed));
    let mut changed = program.clone(); let slot = changed.voices[0].voices[0].states[2]; let write = changed.writes.iter().find(|w| w.slot == slot).unwrap().value;
    let held = match changed.nodes[write].op { Op::Select(_, held, _) => held, _ => panic!("rest-gated commit expected") };
    changed.nodes[held].op = Op::State(changed.voices[0].voices[0].states[0]); mutations.push(("wrong held same-kind state", changed));
    let mut changed = program.clone(); let slot = changed.voices[0].voices[0].states[0]; let write = changed.writes.iter().find(|w| w.slot == slot).unwrap().value;
    // Change a f32 State operand used by the voice body to a sibling's f32 slot.
    let read = (0..write).find(|i| matches!(changed.nodes[*i].op, Op::State(s) if s == slot)).unwrap();
    let foreign = changed.voices[0].voices[1].states[0]; changed.nodes[read].op = Op::State(foreign);
    changed.nodes[read].owner = Some(changed.states[foreign].owner.clone()); mutations.push(("sibling body state", changed));
    for (name, changed) in mutations {
        changed.verify().unwrap_or_else(|error| panic!("mutation {name} must reach compiler checker: {error}"));
        assert!(Plan::lower(&changed).is_err(), "malformed voice metadata admitted: {name}");
    }
    // Confirm the frontend definition carries an actual +0 seed; a body-only
    // mutation remains a valid Plan but must fail exact DLL identity admission.
    assert!(program.nodes.iter().any(|node| matches!(node.op, Op::Constant(Value::F32(v)) if v.to_bits() == 0)));
    let mut plans = Vec::new();
    let parameter = plan.values.iter().position(|v| matches!(v.instruction, Instruction::Parameter(0))).unwrap();
    let mut changed = plan.clone(); changed.values[parameter].instruction = Instruction::Parameter(4); changed.verify().unwrap(); plans.push(changed);
    let mut changed = plan.clone(); let write0 = changed.writes[0].1; let write4 = changed.writes[4].1; changed.writes[0].1 = write4;
    assert_ne!(write0, write4); changed.verify().unwrap(); plans.push(changed);
    let mut changed = plan.clone();
    let sum = program.voices[0].sums[0]; let added = match program.nodes[sum].op { Op::Select(_, _, added) => added, _ => unreachable!() };
    if let Instruction::Binary(_, left, right) = &mut changed.values[added].instruction { std::mem::swap(left, right); } else { panic!("flattened sum must be add"); }
    changed.verify().unwrap(); plans.push(changed);
    let descriptor = module::descriptor(plan).unwrap();
    for changed in &plans {
        let altered = module::descriptor(changed).unwrap(); assert_eq!(&descriptor[..module::HEADER_BYTES], &altered[..module::HEADER_BYTES]); assert_ne!(descriptor, altered);
    }
    for (label, artifact) in artifacts(plan, "voice-identity") {
        drop(unsafe { Instance::load(&artifact.dll, plan, 48000.0).unwrap() });
        for changed in &plans { let error = unsafe { Instance::load(&artifact.dll, changed, 48000.0) }.err().unwrap();
            assert!(error.contains("semantic Plan identity mismatch"), "{label}: {error}"); }
    }
}

#[test]
fn independently_frozen_voice_stream_matches_all_words_states_events_and_partitions() {
    let plan = compile(include_str!("../docs/development/C009/held-out.aud"), None).unwrap();
    assert_eq!(held_out::SOURCE_SHA256.len(), 64); assert_eq!(held_out::MANIFEST_SHA256.len(), 64);
    assert_eq!(plan.state_initial, held_out::INITIAL_STATE); assert_eq!(plan.parameter_initial, held_out::INITIAL_PARAMETERS);
    assert_eq!(plan.persistent_types().unwrap(), [ScalarType::I32, ScalarType::Bool, ScalarType::F32].repeat(3));
    assert_eq!(held_out::OUTPUT[0], 0); assert_eq!(held_out::OUTPUT[1], 0x3f600000);
    assert_eq!(&held_out::STATES[2][3..], &held_out::STATES[1][3..]);
    assert_ne!(&held_out::STATES[9][..3], &held_out::STATES[8][..3]); assert_eq!(&held_out::STATES[10][..3], &held_out::STATES[9][..3]);
    let input: Vec<_> = held_out::INPUT.into_iter().map(f32::from_bits).collect();
    let events: Vec<_> = held_out::EVENTS.into_iter().map(|(offset, parameter, word)| event(offset, parameter, word)).collect();
    for mode in MODES {
        let mut reference = Evaluator::new(&plan);
        for frame in 0..input.len() {
            for (value, word) in reference.parameters_mut().iter_mut().zip(parameter_at(&plan.parameter_initial, &events, frame)) { *value = f32::from_bits(word); }
            let guard = CallerMode::install(mode); let output = reference.tick(&plan, input[frame], 48000.0); assert_eq!(mxcsr(), mode); drop(guard);
            assert_eq!(output.to_bits(), held_out::OUTPUT[frame]);
            assert_eq!(reference.state().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), held_out::STATES[frame]);
        }
    }
    for variant in &mut variants(&plan, "held-out-voices") { for mode in MODES { for partition in held_out::PARTITIONS {
        variant.instance.reprepare(48000.0, 127).unwrap(); let mut output = vec![0.0; input.len()]; let mut start = 0;
        for &frames in partition {
            let end = start + frames; let before = variant.instance.state().to_vec(); let local = local_events(&events, start, end);
            process(variant, &input[start..end], &mut output[start..end], &local, mode);
            if frames == 0 { assert_eq!(variant.instance.state(), before); } else {
                assert_eq!(variant.instance.state(), &held_out::STATES[end - 1]);
                assert_eq!(variant.instance.parameters().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), parameter_at(&plan.parameter_initial, &events, end - 1));
            }
            start = end;
        }
        assert_eq!(start, input.len()); assert_eq!(output.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), held_out::OUTPUT);
        assert_eq!(variant.instance.state(), &held_out::STATES[input.len() - 1]);
        assert_eq!(variant.instance.parameters().iter().map(|v| v.to_bits()).collect::<Vec<_>>(), held_out::FINAL_PARAMETERS);
    }}}
}
