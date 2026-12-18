use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance, ParameterEvent, ProcessError}, module::MAX_EVENTS, native, plan::{Arithmetic, Instruction, Located, Plan}, reference::{equivalent, Evaluator}};
use musicalqlang::Span;
use std::{alloc::{GlobalAlloc, Layout, System}, cell::Cell, fs, path::{Path, PathBuf}, process::Command};

struct Counter;
thread_local! {
    static TRACK: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    static FREES: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACK.try_with(Cell::get).unwrap_or(false) {
            let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        }
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if TRACK.try_with(Cell::get).unwrap_or(false) {
            let _ = FREES.try_with(|count| count.set(count.get() + 1));
        }
        System.dealloc(ptr, layout);
    }
}

#[global_allocator]
static ALLOCATOR: Counter = Counter;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C003"))
        .join("conformance").join(name)
}

fn instance(plan: &Plan, backend: Backend, opt: u8, name: &str, rate: f32) -> Instance {
    let artifact = artifact::build(plan, backend, &directory(name), opt).unwrap();
    unsafe { Instance::load(&artifact.dll, plan, rate).unwrap() }
}

fn variants(plan: &Plan, name: &str, rate: f32) -> Vec<Instance> {
    vec![
        instance(plan, Backend::Native, 3, &format!("{name}-native"), rate),
        instance(plan, Backend::Llvm, 0, &format!("{name}-llvm0"), rate),
        instance(plan, Backend::Llvm, 3, &format!("{name}-llvm3"), rate),
    ]
}

fn block_and_tick(plan: &Plan, name: &str) -> Vec<Instance> {
    let mut modules = Vec::new();
    for (backend, opt, label) in [(Backend::Native, 3, "native"), (Backend::Llvm, 0, "llvm0"), (Backend::Llvm, 3, "llvm3")] {
        let artifact = artifact::build(plan, backend, &directory(&format!("{name}-{label}")), opt).unwrap();
        for mode in [ExecutionMode::Tick, ExecutionMode::Block] {
            let mut module = unsafe { Instance::load(&artifact.dll, plan, 48000.0).unwrap() };
            module.set_execution_mode(mode);
            modules.push(module);
        }
    }
    modules
}

fn state_matches(instance: &Instance, reference: &Evaluator) {
    for (got, expected) in instance.state().iter().zip(reference.state()) {
        assert!(equivalent(f32::from_bits(*got), *expected), "state {got:08x} != {:08x}", expected.to_bits());
    }
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

unsafe fn set_mxcsr(value: u32) {
    std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack));
}

#[test]
fn native_llvm_reference_match_and_state_survives_partitions() {
    let source = include_str!("../examples/recurrence.aud");
    let plan = compile(source, None).unwrap();
    let mut comparisons = 0;
    for rate in [44100.0, 48000.0, 96000.0] {
        let mut reference = Evaluator::new(&plan);
        let mut instances = variants(&plan, &format!("recurrence-{rate}"), rate);
        let mut seed = 0x71c9_e853u32;
        let mut absolute_frame = 0;
        for block in [0, 1, 7, 32, 63, 127, 256, 511, 1024] {
            let input: Vec<f32> = (0..block).map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 8) as f32 / 16777216.0) * 2.0 - 1.0
            }).collect();
            let expected: Vec<f32> = input.iter().map(|x| reference.tick(&plan, *x, rate)).collect();
            for module in &mut instances {
                let mut output = vec![0.0; block];
                module.process(&input, &mut output).unwrap();
                for (i, (got, wanted)) in output.iter().zip(&expected).enumerate() {
                    assert!(equivalent(*got, *wanted), "frame {}: {:08x} != {:08x}", absolute_frame + i, got.to_bits(), wanted.to_bits());
                    comparisons += 1;
                }
                state_matches(module, &reference);
            }
            absolute_frame += block;
        }
    }
    assert_eq!(comparisons, 18189);
}

#[test]
fn analytical_simultaneous_state_and_fault_control() {
    let plan = compile("processor Swap { state a: f32 = 0.25; state b: f32 = 0.5; output y: f32; process { a <- b; b <- a; y = a + b; } }", None).unwrap();
    for module in &mut variants(&plan, "swap", 48000.0) {
        let mut output = [0.0; 7];
        module.process(&[], &mut output).unwrap();
        assert_eq!(output, [0.75; 7]);
        assert_eq!(module.state(), &[0.5f32.to_bits(), 0.25f32.to_bits()]);
        assert_ne!(module.state(), &[0.5f32.to_bits(), 0.5f32.to_bits()]);
        module.reset();
        assert_eq!(module.state(), &[0.25f32.to_bits(), 0.5f32.to_bits()]);
    }
}

#[test]
fn exceptional_values_and_caller_mode_are_preserved() {
    let plan = compile("processor Edge { input x: f32; param p: f32 = 0.5; output y: f32; process { y = -(x * p) / p + x - x; } }", None).unwrap();
    let mut modules = variants(&plan, "exceptional", 48000.0);
    let bits = [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff,
        0x00800000, 0x80800000, 0x3f800000, 0xbf800000, 0x7f7fffff,
        0xff7fffff, 0x7f800000, 0xff800000, 0x7fc00001, 0xffc00001];
    let saved = mxcsr();
    for mode in [0x1f80u32, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5] {
        for word in bits {
            let x = f32::from_bits(word);
            let mut evaluator = Evaluator::new(&plan);
            let expected = evaluator.tick(&plan, x, 48000.0);
            for module in &mut modules {
                let mut output = [0.0];
                unsafe { set_mxcsr(mode); }
                module.process(&[x], &mut output).unwrap();
                let restored = mxcsr();
                unsafe { set_mxcsr(saved); }
                assert_eq!(restored, mode);
                assert!(equivalent(output[0], expected), "mode={mode:04x}, input={word:08x}, got={:08x}, expected={:08x}", output[0].to_bits(), expected.to_bits());
            }
        }
    }
}

#[test]
fn identity_negation_and_sample_rate_abi() {
    for (name, expression) in [("identity", "x"), ("negation", "-x"), ("rate", "x / sample_rate")] {
        let source = format!("processor P {{ input x: f32; output y: f32; process {{ y = {expression}; }} }}");
        let plan = compile(&source, None).unwrap();
        let input = [f32::from_bits(1), f32::from_bits(0x80000000), 0.5, -2.0, 48000.0];
        let mut evaluator = Evaluator::new(&plan);
        let expected: Vec<_> = input.iter().map(|x| evaluator.tick(&plan, *x, 48000.0)).collect();
        for module in &mut variants(&plan, name, 48000.0) {
            let mut output = [0.0; 5];
            module.process(&input, &mut output).unwrap();
            for (a, b) in output.iter().zip(&expected) { assert!(equivalent(*a, *b)); }
        }
    }
    let mut plan = compile("processor Literal { output y: f32; process { y = 1.0; } }", None).unwrap();
    for word in [1u32, 0x80000001] {
        plan.values[0].instruction = Instruction::Constant(word);
        let expected_ir = musicalqcompiler::llvm::emit(&plan).unwrap();
        let under_daz = {
            let _mode = musicalqcompiler::reference::ModeGuard::enter();
            musicalqcompiler::llvm::emit(&plan).unwrap()
        };
        assert_eq!(expected_ir, under_daz);
        for module in &mut variants(&plan, &format!("literal-{word:08x}"), 48000.0) {
            let mut output = [0.0];
            module.process(&[], &mut output).unwrap();
            assert_eq!(output[0].to_bits(), word);
        }
    }
}

#[test]
fn parameters_at_exact_split_reset_and_instance_isolation() {
    let plan = compile(include_str!("../examples/gain.aud"), None).unwrap();
    for module in &mut variants(&plan, "events", 48000.0) {
        let input = [1.0; 63];
        let mut output = [0.0; 63];
        module.process(&input[..17], &mut output[..17]).unwrap();
        module.parameters_mut()[0] = 0.25;
        module.process(&input[17..], &mut output[17..]).unwrap();
        assert_eq!(&output[..17], &[0.5; 17]);
        assert_eq!(&output[17..], &[0.25; 46]);
        module.reset();
        assert_eq!(module.parameters_mut()[0], 0.25);
    }
    let source = include_str!("../examples/decay.aud");
    let plan = compile(source, None).unwrap();
    let artifact = artifact::build(&plan, Backend::Native, &directory("isolation"), 3).unwrap();
    let mut a = unsafe { Instance::load(&artifact.dll, &plan, 48000.0).unwrap() };
    let b = unsafe { Instance::load(&artifact.dll, &plan, 48000.0).unwrap() };
    a.process(&[], &mut [0.0; 32]).unwrap();
    assert_ne!(a.state(), b.state());
    assert_eq!(b.state(), &plan.state_initial);
}

fn text_section(coff: &[u8]) -> &[u8] {
    let sections = u16::from_le_bytes(coff[2..4].try_into().unwrap()) as usize;
    for i in 0..sections {
        let start = 20 + 40 * i;
        if &coff[start..start + 8] == b".text\0\0\0" {
            let size = u32::from_le_bytes(coff[start + 16..start + 20].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(coff[start + 20..start + 24].try_into().unwrap()) as usize;
            return &coff[offset..offset + size];
        }
    }
    panic!("no text section");
}

#[test]
fn original_encoder_matches_trusted_assembler_bytes() {
    for extra in [0, 32, 256] {
        let mut plan = compile("processor Encode { input x: f32; param p: f32 = 0.125; state s: f32 = 0.5; output y: f32; process { let a = -x; let b = (a + s) * p; y = b / sample_rate - x; s <- b; } }", None).unwrap();
        for _ in 0..extra {
            plan.values.push(Located { instruction: Instruction::Constant(0x80000000), span: Span::default() });
        }
        let encoded = native::encode(&plan).unwrap();
        let reference = encoded.assembly.lines().map(|line| {
            if line.contains("ptr [") { line.replacen("  ", "  {disp32} ", 1) } else { line.to_owned() }
        }).collect::<Vec<_>>().join("\n") + "\n";
        let dir = directory(&format!("encoder-{extra}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("reference.s"), reference).unwrap();
        let status = Command::new(artifact::tool("clang")).args(["--target=x86_64-pc-windows-msvc", "-c"])
            .arg(dir.join("reference.s")).arg("-o").arg(dir.join("reference.obj")).output().unwrap();
        assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
        assert_eq!(encoded.bytes, text_section(&fs::read(dir.join("reference.obj")).unwrap()));
        assert_eq!(encoded.bytes, text_section(&native::coff(&encoded.bytes).unwrap()));
    }
}

#[test]
fn processing_and_invalid_input_do_not_allocate_or_mutate_on_error() {
    let plan = compile(include_str!("../examples/recurrence.aud"), None).unwrap();
    for module in &mut variants(&plan, "allocations", 48000.0) {
        let input = [0.25; 63];
        let mut output = [0.0; 63];
        ALLOCATIONS.with(|x| x.set(0));
        FREES.with(|x| x.set(0));
        TRACK.with(|x| x.set(true));
        let mut valid = true;
        for _ in 0..1000 { valid &= module.process(&input, &mut output).is_ok(); }
        let invalid = module.process(&input[..1], &mut output);
        TRACK.with(|x| x.set(false));
        assert!(valid);
        assert_eq!(invalid, Err(ProcessError::InvalidBuffers));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert_eq!(FREES.with(Cell::get), 0);
        let before = module.state().to_vec();
        let mut unchanged = [123.0; 63];
        assert_eq!(module.process(&input[..1], &mut unchanged), Err(ProcessError::InvalidBuffers));
        assert_eq!(module.state(), before);
        assert_eq!(unchanged, [123.0; 63]);
    }
}

#[test]
fn invalid_plans_and_unsupported_source_fail_honestly() {
    let mut plan = compile(include_str!("../examples/recurrence.aud"), None).unwrap();
    plan.values[0].instruction = Instruction::Binary(Arithmetic::Add, 0, 0);
    assert!(plan.verify().is_err());
    assert!(native::encode(&plan).is_err());
    let mut plan = compile(include_str!("../examples/recurrence.aud"), None).unwrap();
    plan.writes.push(plan.writes[0]);
    assert!(plan.verify().is_err());
    assert!(compile("processor Invalid { input x: f32; output y: f32; process { y = x + 1; } }", None).is_err());
    let source = "processor Unsupported { input x: f32; delay history: f32[8]; output y: f32; process { y = tap(history, 1.0); history <- x; } }";
    let error = compile(source, None).unwrap_err();
    assert!(error.contains("unsupported compiler feature: delay lowering; no backend fallback"));
    assert!(Backend::parse("imaginary").is_err());
}

#[test]
fn exact_event_timeline_matches_integer_oracle_under_partitioning() {
    let plan = compile(include_str!("../examples/accumulator.aud"), None).unwrap();
    let events = [
        ParameterEvent { offset: 0, parameter: 0, value: 0.25 },
        ParameterEvent { offset: 1, parameter: 0, value: 0.5 },
        ParameterEvent { offset: 16, parameter: 0, value: 0.25 },
        ParameterEvent { offset: 17, parameter: 0, value: 0.5 },
        ParameterEvent { offset: 17, parameter: 0, value: 1.0 },
        ParameterEvent { offset: 63, parameter: 0, value: 0.0 },
        ParameterEvent { offset: 127, parameter: 0, value: -0.25 },
        ParameterEvent { offset: 4095, parameter: 0, value: 0.5 },
    ];
    let unit_changes = [(0, 1), (1, 2), (16, 1), (17, 2), (17, 4), (63, 0), (127, -1), (4095, 2)];
    let oracle = |delay: usize| {
        let mut quarter_sum = 0i32;
        let mut quarter_gain = 2;
        (0..4096).map(|frame| {
            for &(offset, gain) in &unit_changes {
                if offset + delay == frame { quarter_gain = gain; }
            }
            quarter_sum += quarter_gain;
            quarter_sum as f32 * 0.25
        }).collect::<Vec<_>>()
    };
    let expected = oracle(0);
    assert_ne!(expected, oracle(1));
    for module in &mut block_and_tick(&plan, "integer-events") {
        let input = [1.0; 4096];
        let mut output = [0.0; 4096];
        module.process_events(&input, &mut output, &events).unwrap();
        assert_eq!(output.as_slice(), expected);
        assert_eq!(module.state(), &[expected[4095].to_bits()]);
        assert_eq!(module.parameters(), &[0.5]);
        module.reprepare(48000.0, 4096).unwrap();
        output.fill(123.0);
        let mut start = 0;
        for frames in [1, 7, 9, 46, 64, 127, 256, 511, 1024, 2051] {
            let end = start + frames;
            let local: Vec<_> = events.iter().filter(|e| (start..end).contains(&(e.offset as usize)))
                .map(|e| ParameterEvent { offset: e.offset - start as u32, ..*e }).collect();
            module.process_events(&input[start..end], &mut output[start..end], &local).unwrap();
            assert_eq!(module.state(), &[expected[end - 1].to_bits()]);
            start = end;
        }
        assert_eq!(start, 4096);
        assert_eq!(output.as_slice(), expected);
        assert_eq!(module.parameters(), &[0.5]);
    }
}

#[test]
fn late_event_errors_are_atomic_and_callback_does_not_allocate() {
    let plan = compile(include_str!("../examples/accumulator.aud"), None).unwrap();
    let good = ParameterEvent { offset: 0, parameter: 0, value: 0.25 };
    let invalid = [
        vec![good, ParameterEvent { offset: 62, parameter: 1, value: 1.0 }],
        vec![good, ParameterEvent { offset: 63, parameter: 0, value: 1.0 }],
        vec![ParameterEvent { offset: 17, ..good }, ParameterEvent { offset: 16, ..good }],
        vec![good; MAX_EVENTS + 1],
    ];
    for module in &mut block_and_tick(&plan, "late-errors") {
        let input = [1.0; 63];
        for events in &invalid {
            let before = module.state().to_vec();
            let params = module.parameters().to_vec();
            let mut output = [123.0; 63];
            let saved = mxcsr();
            unsafe { set_mxcsr(0x9fe5); }
            ALLOCATIONS.with(|x| x.set(0));
            FREES.with(|x| x.set(0));
            TRACK.with(|x| x.set(true));
            let result = module.process_events(&input, &mut output, events);
            TRACK.with(|x| x.set(false));
            let restored = mxcsr();
            unsafe { set_mxcsr(saved); }
            assert_eq!(result, Err(ProcessError::InvalidEvents));
            assert_eq!(module.state(), before);
            assert_eq!(module.parameters(), params);
            assert_eq!(output, [123.0; 63]);
            assert_eq!(restored, 0x9fe5);
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            assert_eq!(FREES.with(Cell::get), 0);
        }
        let mut output = [0.0; 63];
        ALLOCATIONS.with(|x| x.set(0));
        FREES.with(|x| x.set(0));
        TRACK.with(|x| x.set(true));
        let mut ok = true;
        for _ in 0..1000 { ok &= module.process_events(&input, &mut output, &[good]).is_ok(); }
        TRACK.with(|x| x.set(false));
        assert!(ok);
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert_eq!(FREES.with(Cell::get), 0);
        let before = module.state().to_vec();
        assert_eq!(module.process_events(&input, &mut [], &[good]), Err(ProcessError::InvalidEvents));
        module.process(&input, &mut []).unwrap();
        assert_eq!(module.state(), before);
        let max_events = [good; MAX_EVENTS];
        module.process_events(&input, &mut output, &max_events).unwrap();
    }
}

#[test]
fn in_place_preparation_reset_and_lifetime_obey_contract() {
    let plan = compile(include_str!("../examples/recurrence.aud"), None).unwrap();
    for module in &mut block_and_tick(&plan, "in-place") {
        let input = [0.25; 63];
        let mut expected = [0.0; 63];
        module.process(&input, &mut expected).unwrap();
        let state = module.state().to_vec();
        module.reset();
        let mut samples = input;
        module.process_in_place(&mut samples, &[]).unwrap();
        assert_eq!(samples, expected);
        assert_eq!(module.state(), state);
        module.parameters_mut()[0] = 0.25;
        module.reset();
        assert_eq!(module.parameters(), &[0.25]);
        assert_eq!(module.state(), plan.state_initial);
        assert_eq!(module.max_frames(), 4096);
        assert_eq!(module.sample_rate(), 48000.0);
        assert!(module.reprepare(f32::NAN, 1).is_err());
        assert!(module.reprepare(48000.0, 0).is_err());
        assert!(module.reprepare(48000.0, 4097).is_err());
        assert_eq!(module.parameters(), &[0.25]);
        assert_eq!(module.max_frames(), 4096);
        module.reprepare(96000.0, 63).unwrap();
        assert_eq!(module.parameters(), &[0.125]);
        assert_eq!(module.sample_rate(), 96000.0);
        assert_eq!(module.max_frames(), 63);
        let mut too_large = [123.0; 64];
        assert_eq!(module.process(&[1.0; 64], &mut too_large), Err(ProcessError::InvalidBuffers));
        assert_eq!(too_large, [123.0; 64]);
        assert_eq!(module.state(), plan.state_initial);
    }
    let plan = compile(include_str!("../examples/decay.aud"), None).unwrap();
    let artifact = artifact::build(&plan, Backend::Native, &directory("drop-isolation"), 3).unwrap();
    let a = unsafe { Instance::load(&artifact.dll, &plan, 48000.0).unwrap() };
    let mut b = unsafe { Instance::load(&artifact.dll, &plan, 48000.0).unwrap() };
    drop(a);
    b.process(&[123.0; 7], &mut [0.0; 63]).unwrap();
    assert_ne!(b.state(), plan.state_initial);
}

#[test]
fn block_and_tick_recurrence_and_simultaneous_state_match() {
    for (name, source) in [("recurrence-paired", include_str!("../examples/recurrence.aud")),
        ("swap-paired", "processor Swap { state a: f32 = 0.25; state b: f32 = 0.5; output y: f32; process { a <- b; b <- a; y = a + b; } }")] {
        let plan = compile(source, None).unwrap();
        let mut modules = block_and_tick(&plan, name);
        let mut evaluator = Evaluator::new(&plan);
        let mut seed = 0x19de_33abu32;
        for frames in [1, 7, 63, 127, 4096] {
            let input: Vec<_> = (0..frames).map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((seed >> 8) as f32 / 16777216.0) - 0.5
            }).collect();
            let expected: Vec<_> = input.iter().map(|x| evaluator.tick(&plan, *x, 48000.0)).collect();
            for module in &mut modules {
                let mut output = vec![0.0; frames];
                module.process(&input, &mut output).unwrap();
                for (got, want) in output.iter().zip(&expected) { assert!(equivalent(*got, *want)); }
                state_matches(module, &evaluator);
            }
        }
    }
}

#[test]
fn ssa_arithmetic_obeys_daz_and_rounding_with_constant_operands() {
    let saved = mxcsr();
    for word in [1u32, 0x80000001] {
        let mut plan = compile("processor Probe { output y: f32; process { y = 1.0 * 1.0; } }", None).unwrap();
        plan.values[0].instruction = Instruction::Constant(word);
        for module in &mut block_and_tick(&plan, &format!("constant-daz-{word:08x}")) {
            for mode in [0x1f80u32, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5] {
                let mut output = [123.0; 7];
                unsafe { set_mxcsr(mode); }
                module.process(&[], &mut output).unwrap();
                let restored = mxcsr();
                unsafe { set_mxcsr(saved); }
                assert_eq!(restored, mode);
                for value in output { assert_eq!(value.to_bits(), word & 0x80000000); }
            }
        }
    }
    let plan = compile("processor Round { output y: f32; process { y = 1.0 + 0.000000059604644775390625; } }", None).unwrap();
    for module in &mut block_and_tick(&plan, "rounding-paired") {
        for mode in [0x3f80u32, 0x5f80, 0x7f80, 0x9fe5] {
            unsafe { set_mxcsr(mode); }
            let mut output = [123.0; 7];
            module.process(&[], &mut output).unwrap();
            let restored = mxcsr();
            unsafe { set_mxcsr(saved); }
            assert_eq!(restored, mode);
            assert_eq!(output, [1.0; 7]);
        }
    }
    let plan = compile("processor Copy { param p: f32 = 0.0; output y: f32; process { y = p; } }", None).unwrap();
    for module in &mut block_and_tick(&plan, "parameter-bits") {
        for word in [0u32, 0x80000000, 1, 0x80000001, 0x7f800000, 0x7fc000ab] {
            let value = f32::from_bits(word);
            let events = [ParameterEvent { offset: 0, parameter: 0, value }];
            let mut output = [123.0; 7];
            module.process_events(&[], &mut output, &events).unwrap();
            assert_eq!(module.parameters()[0].to_bits(), word);
            for got in output { assert_eq!(got.to_bits(), word); }
        }
    }
}
