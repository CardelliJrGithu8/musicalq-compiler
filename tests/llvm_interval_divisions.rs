//! C022: independent source-authored controls for opt-in first-frame division capture.
//! This file supplies literal dyadic words and a separate one-operation DIVSS oracle.
use musicalqcompiler::{artifact::{self, Artifact, Backend}, compile,
    host::{ExecutionMode, Instance, ParameterEvent, ProcessError},
    llvm::{self, IntervalDivisions, Literals, Options}, module::{self, BlockV1},
    plan::{Arithmetic, Instruction, Located, Plan, ScalarType}, reference::Evaluator};
use musicalqlang::Span;
use std::{ffi::c_void, fs, mem, path::{Path, PathBuf}, sync::OnceLock};

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const SENTINEL: u32 = 0x7fc02245;
const RATES: [u32; 3] = [8000, 48000, 192000];
const POLY: &str = include_str!("../docs/development/C013/poly.aud");
const TIMELINE: &str = "processor RatioTimeline { input x:f32; param pitch:f32=2000.0;
 state phase:f32=0.0; state count:i32=0; state flag:bool=true; output y:f32; process {
 let coefficient=pitch/sample_rate; let step=phase+coefficient; let next=step+x;
 let next_count=count+1; y=select(flag,next,phase);
 phase <- next; count <- next_count; flag <- !flag; } }";
const DYADIC_OUTPUT: [u32; 8] = [0x3e800000, 0x3e800000, 0x3f800000, 0x3f800000,
    0x3fd00000, 0x3fd00000, 0x40300000, 0x40300000];
const DYADIC_STATES: [[u32; 3]; 8] = [[0x3e800000, 1, 0], [0x3f000000, 2, 1],
    [0x3f800000, 3, 0], [0x3fc00000, 4, 1], [0x3fd00000, 5, 0], [0x3fe00000, 6, 1],
    [0x40300000, 7, 0], [0x40300000, 8, 1]];
// Explicit bit literals, independently derived from the integer event schedule.
const DYADIC_EVENTS: [(u32, u32, u32); 7] = [(0, 0, 0x447a0000), (0, 0, 0x44fa0000),
    (2, 0, 0x457a0000), (4, 0, 0x457a0000), (4, 0, 0x447a0000),
    (6, 0, 0x45fa0000), (7, 0, 0)];
const DYADIC_PARAMS: [[u32; 1]; 8] = [[0x44fa0000], [0x44fa0000], [0x457a0000],
    [0x457a0000], [0x447a0000], [0x447a0000], [0x45fa0000], [0]];

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C022"))
        .join("llvm-interval-divisions").join(name)
}
fn write(name: &str, file: &str, content: impl AsRef<[u8]>) {
    let root = directory(name); fs::create_dir_all(&root).unwrap(); fs::write(root.join(file), content).unwrap();
}
fn words(samples: &[f32]) -> Vec<u32> { samples.iter().map(|v| v.to_bits()).collect() }
fn floats(bits: &[u32]) -> Vec<f32> { bits.iter().copied().map(f32::from_bits).collect() }
fn nan(word: u32) -> bool { word & 0x7fff_ffff > 0x7f80_0000 }
fn equal_arithmetic(actual: u32, expected: u32) -> bool { actual == expected || nan(actual) && nan(expected) }
fn json(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() { match c {
        '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"),
        '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"), _ => out.push(c),
    }} out.push('"'); out
}
fn mxcsr() -> u32 {
    let mut word = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut word, options(nostack, preserves_flags)); }
    word
}
unsafe fn set_mxcsr(word: u32) { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &word, options(nostack)); }
struct CallerMode(u32);
impl CallerMode { fn install(word: u32) -> Self { let old = mxcsr(); unsafe { set_mxcsr(word); } Self(old) } }
impl Drop for CallerMode { fn drop(&mut self) { unsafe { set_mxcsr(self.0); } } }

fn plan(name: &str, values: Vec<Instruction>, output: usize) -> Plan {
    Plan { delays: vec![], channels: None, completion: None, tables: vec![], name: name.into(), has_input: false,
        values: values.into_iter().map(|instruction| Located { instruction, span: Span::default() }).collect(),
        state_initial: vec![], state_types: vec![], parameter_initial: vec![], writes: vec![], output }
}
struct Matrix { plan: Plan, name: String, images: Vec<(String, u8, IntervalDivisions, Artifact)> }
impl Matrix {
    fn build(plan: Plan, source: Option<&str>, name: &str, literals: Literals) -> Self {
        write(name, "plan.txt", plan.dump()); write(name, "descriptor.bin", module::descriptor(&plan).unwrap());
        if let Some(source) = source { write(name, "source.aud", source); }
        let before = (plan.dump(), module::descriptor(&plan).unwrap());
        let mut images = Vec::new(); let mut results = Vec::new();
        for opt in [0, 3] { for policy in [IntervalDivisions::Legacy, IntervalDivisions::FirstFrame] {
            let label = format!("{}-O{opt}", if policy == IntervalDivisions::Legacy { "baseline" } else { "candidate" });
            let options = Options { literals, ..Options::default() };
            let image = artifact::build_with_interval_divisions(&plan, Backend::Llvm, &directory(name).join(&label), opt, options, policy).unwrap();
            let ir = fs::read_to_string(image.dll.with_extension("ll")).unwrap();
            assert_eq!(ir, llvm::emit_with_interval_divisions(&plan, options, policy).unwrap() + &module::llvm_query(&before.1).unwrap());
            assert_eq!(fs::read(image.dll.with_extension("descriptor.bin")).unwrap(), before.1);
            let metadata = fs::read_to_string(image.dll.with_extension("metadata.json")).unwrap();
            let selected = policy == IntervalDivisions::FirstFrame;
            assert_eq!(metadata.contains("\"llvm_interval_divisions\": \"first-frame\""), selected);
            assert_eq!(metadata.contains("\"volatile_reads\": \"per-frame-unchanged\""), selected);
            results.push(format!("{{\"label\":{},\"opt\":{opt},\"policy\":{},\"dll\":{},\"descriptor_equal\":true}}",
                json(&label), json(if selected { "first-frame" } else { "legacy" }), json(&image.dll.display().to_string())));
            images.push((label, opt, policy, image));
        }}
        assert_eq!(before, (plan.dump(), module::descriptor(&plan).unwrap()));
        write(name, "build-results.json", format!("[{}]\n", results.join(",\n")));
        Self { plan, name: name.into(), images }
    }
}
fn timeline(literals: Literals) -> &'static Matrix {
    static LEGACY: OnceLock<Matrix> = OnceLock::new(); static INTERNED: OnceLock<Matrix> = OnceLock::new();
    let (cell, name) = if literals == Literals::Legacy { (&LEGACY, "timeline-legacy") } else { (&INTERNED, "timeline-interned") };
    cell.get_or_init(|| Matrix::build(compile(TIMELINE, None).unwrap(), Some(TIMELINE), name, literals))
}
fn local_events(events: &[(u32, u32, u32)], start: usize, end: usize) -> Vec<ParameterEvent> {
    events.iter().filter(|(offset, _, _)| (*offset as usize) >= start && (*offset as usize) < end)
        .map(|(offset, parameter, word)| ParameterEvent { offset: *offset - start as u32, parameter: *parameter, value: f32::from_bits(*word) }).collect()
}
fn check_words(actual: &[u32], expected: &[u32], nan_slots: &[usize], context: &str) {
    assert_eq!(actual.len(), expected.len(), "{context}");
    for (slot, (a, e)) in actual.iter().zip(expected).enumerate() {
        assert!(*a == *e || nan_slots.contains(&slot) && nan(*a) && nan(*e), "{context}: slot {slot}, {a:08x} != {e:08x}");
    }
}
#[allow(clippy::too_many_arguments)]
fn trace(matrix: &Matrix, rate: u32, input: &[u32], output: &[u32], states: &[Vec<u32>], parameters: &[Vec<u32>],
    events: &[(u32, u32, u32)], partitions: &[&[usize]], output_nan: bool, state_nan: &[usize], case: &str) -> Vec<String> {
    assert_eq!(output.len(), states.len()); assert_eq!(output.len(), parameters.len());
    let mut observations = Vec::new();
    for (label, _, _, image) in &matrix.images { for caller in MODES { for partition in partitions {
        for execution in [ExecutionMode::Block, ExecutionMode::Tick] { for in_place in [false, true] {
            let context = format!("{}/{label}/{case}/{rate}/{caller:x}/{partition:?}/{execution:?}/{in_place}", matrix.name);
            let mut instance = unsafe { Instance::load_prepared(&image.dll, &matrix.plan, rate as f32, output.len()).unwrap() };
            instance.set_execution_mode(execution);
            let input = floats(input); let mut actual = if in_place && matrix.plan.has_input { input.clone() }
                else { vec![f32::from_bits(SENTINEL); output.len()] };
            let mut start = 0; let mut boundaries = Vec::new();
            for frames in *partition {
                let end = start + frames; let old_state = instance.state().to_vec(); let old_params = words(instance.parameters());
                let events = local_events(events, start, end);
                let guard = CallerMode::install(caller);
                let result = if in_place { instance.process_in_place(&mut actual[start..end], &events) }
                    else { instance.process_events(if matrix.plan.has_input { &input[start..end] } else { &[] }, &mut actual[start..end], &events) };
                let restored = mxcsr(); drop(guard); result.unwrap();
                assert_eq!(restored, caller, "{context}: entire caller MXCSR");
                if *frames == 0 { assert_eq!(instance.state(), old_state); assert_eq!(words(instance.parameters()), old_params); }
                else {
                    check_words(instance.state(), &states[end - 1], state_nan, &format!("{context}: state at {end}"));
                    assert_eq!(words(instance.parameters()), parameters[end - 1], "{context}: parameters at {end}");
                    for frame in start..end { assert!(actual[frame].to_bits() == output[frame]
                        || output_nan && equal_arithmetic(actual[frame].to_bits(), output[frame]), "{context}: output at {frame}"); }
                }
                boundaries.push(format!("{{\"end\":{end},\"frames\":{frames},\"state_words\":{:?},\"parameter_words\":{:?},\"mxcsr\":{restored}}}",
                    instance.state(), words(instance.parameters()))); start = end;
            }
            assert_eq!(start, output.len());
            observations.push(format!("{{\"label\":{},\"case\":{},\"rate\":{rate},\"caller_mxcsr\":{caller},\"partition\":{partition:?},\"execution\":{},\"in_place\":{in_place},\"output_words\":{:?},\"boundaries\":[{}]}}",
                json(label), json(case), json(match execution { ExecutionMode::Block => "block", ExecutionMode::Tick => "tick" }), words(&actual), boundaries.join(",")));
        }}
    }}}
    observations
}

#[test]
fn exact_direct_selection_preserves_default_tick_ir_and_volatile_definition_order() {
    use Instruction::*;
    let mut witness = plan("ExactDirectMatcher", vec![Parameter(0), SampleRate, Binary(Arithmetic::Div, 0, 1),
        Binary(Arithmetic::Div, 0, 1), Parameter(1), Binary(Arithmetic::Div, 4, 1), State(0), Input,
        Constant(0x3f800000), BoolConstant(false), Neg(0), Select(9, 0, 4), Binary(Arithmetic::Add, 0, 4),
        Binary(Arithmetic::Div, 1, 0), Binary(Arithmetic::Div, 6, 1), Binary(Arithmetic::Div, 7, 1),
        Binary(Arithmetic::Div, 8, 1), Binary(Arithmetic::Div, 0, 8), Binary(Arithmetic::Div, 10, 1),
        Binary(Arithmetic::Div, 11, 1), Binary(Arithmetic::Div, 12, 1), Binary(Arithmetic::Div, 8, 8)], 2);
    witness.has_input = true; witness.state_initial = vec![0]; witness.parameter_initial = vec![0, 0]; witness.writes = vec![(0, 14)];
    assert_eq!(llvm::interval_division_values(&witness).unwrap(), vec![2, 3, 5]);
    let identity = module::descriptor(&witness).unwrap(); let before = witness.dump();
    for literals in [Literals::Legacy, Literals::Interned] { for tick_noimplicitfloat in [false, true] {
        let options = Options { literals, tick_noimplicitfloat };
        let baseline = llvm::emit_with_options(&witness, options).unwrap();
        assert_eq!(baseline, llvm::emit_with_interval_divisions(&witness, options, IntervalDivisions::Legacy).unwrap());
        let candidate = llvm::emit_with_interval_divisions(&witness, options, IntervalDivisions::FirstFrame).unwrap();
        let (tick, body) = baseline.split_once("\ndefine void @mq_process_v1").unwrap();
        let (new_tick, new_body) = candidate.split_once("\ndefine void @mq_process_v1").unwrap(); assert_eq!(tick, new_tick);
        let volatile = |text: &str| text.lines().filter(|line| line.contains(" volatile ")).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(volatile(body), volatile(new_body), "complete ordered volatile definition trace");
        let strict_unselected = |text: &str| text.lines().filter(|line| line.contains("@llvm.experimental.constrained.")
            && ![2, 3, 5].iter().any(|id| line.contains(&format!("%v{id} =")) || line.contains(&format!("%interval_result{id} ="))))
            .map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(strict_unselected(body), strict_unselected(new_body), "all unselected strict work remains eager in original order");
        for id in [2, 3, 5] {
            let operand = if id == 5 { 4 } else { 0 };
            let expected = format!("%interval_result{id} = call float @llvm.experimental.constrained.fdiv.f32(float %v{operand}, float %rate, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp");
            assert_eq!(new_body.matches(&expected).count(), 1);
            assert!(new_body.contains(&format!("br i1 %interval_first, label %interval_compute{id}, label %interval_reuse{id}")));
            assert!(new_body.contains(&format!("%interval_cache{id} = phi float [ 0.000000e+00, %setup ], [ %v{id}, %interval_latch ]")));
        }
        assert!(new_body.contains("%interval_first = icmp eq i64 %frame, 0"));
        assert!(new_body.contains("br i1 %empty, label %done, label %setup"));
        let name = format!("scope-{:?}-{tick_noimplicitfloat}", literals);
        write(&name, "baseline.ll", baseline + &module::llvm_query(&identity).unwrap());
        write(&name, "candidate.ll", candidate + &module::llvm_query(&identity).unwrap());
        write(&name, "plan.txt", &before); write(&name, "descriptor.bin", &identity);
        write(&name, "selection.json", "{\"expected_values\":[2,3,5],\"tick_ir_equal\":true,\"ordered_volatile_definitions_equal\":true,\"unselected_strict_definitions_equal\":true}\n");
    }}
    assert_eq!(before, witness.dump()); assert_eq!(identity, module::descriptor(&witness).unwrap());
    let mut none = witness.clone(); for value in &mut none.values { if matches!(value.instruction, Binary(Arithmetic::Div, 0, 1) | Binary(Arithmetic::Div, 4, 1)) {
        value.instruction = Binary(Arithmetic::Div, 1, 0);
    }}
    none.verify().unwrap();
    assert!(llvm::interval_division_values(&none).unwrap().is_empty());
    assert_eq!(llvm::emit_with_options(&none, Options::default()).unwrap(),
        llvm::emit_with_interval_divisions(&none, Options::default(), IntervalDivisions::FirstFrame).unwrap());
    let mut malformed = witness.clone(); malformed.values[2].instruction = Binary(Arithmetic::Div, 2, 1);
    assert_eq!(llvm::interval_division_values(&malformed).unwrap_err(), malformed.verify().unwrap_err());
    let mut bad_slot = witness.clone(); bad_slot.values[0].instruction = Parameter(2);
    let mut bad_type = witness.clone(); bad_type.values[0].instruction = IntConstant(1);
    let mut errors = Vec::new();
    for (name, invalid) in [("forward", &malformed), ("parameter-slot", &bad_slot), ("operand-type", &bad_type)] {
        let error = invalid.verify().unwrap_err();
        assert_eq!(llvm::interval_division_values(invalid).unwrap_err(), error);
        assert_eq!(llvm::emit_with_interval_divisions(invalid, Options::default(), IntervalDivisions::FirstFrame).unwrap_err(), error);
        errors.push(format!("{{\"case\":{},\"plan\":{},\"expected_error\":{}}}", json(name), json(&invalid.dump()), json(&error)));
    }
    write("preflight", "invalid-plans.json", format!("[{}]\n", errors.join(",\n")));
    for backend in [Backend::Native, Backend::NativeAllocated] {
        let rejected = directory(&format!("api-rejected-{}", backend.name())); assert!(!rejected.exists());
        assert!(artifact::build_with_interval_divisions(&witness, backend, &rejected, 3, Options::default(), IntervalDivisions::FirstFrame).is_err());
        assert!(!rejected.exists());
    }
    for (name, p, opt) in [("bad-plan", &malformed, 3), ("bad-opt", &witness, 2)] {
        let rejected = directory(name); assert!(!rejected.exists());
        assert!(artifact::build_with_interval_divisions(p, Backend::Llvm, &rejected, opt, Options::default(), IntervalDivisions::FirstFrame).is_err());
        assert!(!rejected.exists());
    }
}

#[test]
fn rational_events_partitions_typed_states_and_both_literal_policies_match_literal_oracle() {
    let states = DYADIC_STATES.iter().map(|v| v.to_vec()).collect::<Vec<_>>();
    let parameters = DYADIC_PARAMS.iter().map(|v| v.to_vec()).collect::<Vec<_>>();
    let partitions: [&[usize]; 5] = [&[8], &[1; 8], &[2, 2, 2, 1, 1], &[3, 0, 2, 3], &[0, 1, 0, 4, 0, 3, 0]];
    for literals in [Literals::Legacy, Literals::Interned] {
        let matrix = timeline(literals);
        assert_eq!(matrix.plan.state_initial, vec![0, 0, 1]);
        assert_eq!(matrix.plan.state_types, vec![ScalarType::F32, ScalarType::I32, ScalarType::Bool]);
        let observations = trace(matrix, 8000, &[0; 8], &DYADIC_OUTPUT, &states, &parameters, &DYADIC_EVENTS, &partitions, false, &[], "dyadic");
        let events = DYADIC_EVENTS.iter().map(|(f, p, w)| format!("[{f},{p},{w}]")).collect::<Vec<_>>().join(",");
        write(&matrix.name, "oracle.json", format!("{{\"oracle\":\"handwritten exact dyadic recurrence table; no evaluator\",\"rate\":8000,\"input_words\":[0,0,0,0,0,0,0,0],\"output_words\":{DYADIC_OUTPUT:?},\"state_words\":{DYADIC_STATES:?},\"parameter_words\":{DYADIC_PARAMS:?},\"events\":[{events}],\"caller_modes\":{MODES:?}}}\n"));
        write(&matrix.name, "observations.json", format!("[{}]\n", observations.join(",\n")));
    }
}

fn divss_oracle(numerator: u32, denominator: u32) -> (u32, u32) {
    let guard = CallerMode::install(0x9fc0); let mut a = f32::from_bits(numerator); let b = f32::from_bits(denominator);
    unsafe { std::arch::asm!("divss {a}, {b}", a=inout(xmm_reg) a, b=in(xmm_reg) b, options(nostack)); }
    let result = a.to_bits(); let flags = mxcsr(); drop(guard); (result, flags)
}
#[test]
fn exceptional_division_uses_independent_divss_and_preserves_exact_raw_transport_and_caller_modes() {
    use Instruction::*;
    let mut p = plan("DivisionEdgeWords", vec![Parameter(0), SampleRate, Binary(Arithmetic::Div, 0, 1),
        BoolConstant(false), Constant(0x7f801234), Select(3, 2, 4), Neg(0), Constant(0x3f800000),
        Constant(0), Binary(Arithmetic::Div, 7, 8), Binary(Arithmetic::Div, 8, 8), Binary(Arithmetic::Div, 0, 1)], 2);
    p.state_initial = vec![0; 4]; p.parameter_initial = vec![0]; p.writes = vec![(0, 2), (1, 0), (2, 5), (3, 6)];
    assert_eq!(llvm::interval_division_values(&p).unwrap(), vec![2, 11]);
    let matrix = Matrix::build(p, None, "edge-words", Literals::Interned);
    let keys: [u32; 17] = [0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff, 0x00800000,
        0x80800000, 0x3f800000, 0xbf800000, 0x3eaaaaab, 0x7f7fffff, 0xff7fffff,
        0x7f800000, 0xff800000, 0x7fc05678, 0x7f801234];
    let partitions: [&[usize]; 3] = [&[7], &[1; 7], &[0, 2, 0, 1, 4, 0]];
    let mut oracles = Vec::new(); let mut observations = Vec::new();
    for rate in RATES { for (case, key) in keys.iter().enumerate() {
        let schedule = [(0, 0, *key), (2, 0, keys[(case + 1) % keys.len()]), (5, 0, *key)];
        let mut parameter = 0; let mut output = Vec::new(); let mut states = Vec::new(); let mut parameters = Vec::new(); let mut flags = Vec::new();
        for frame in 0..7 { for (offset, _, word) in schedule { if offset == frame { parameter = word; } }
            let (quotient, flag) = divss_oracle(parameter, (rate as f32).to_bits());
            output.push(quotient); flags.push(flag); states.push(vec![quotient, parameter, 0x7f801234, parameter ^ 0x80000000]); parameters.push(vec![parameter]);
        }
        let label = format!("word-{case}");
        observations.extend(trace(&matrix, rate, &[], &output, &states, &parameters, &schedule, &partitions, true, &[0], &label));
        let events = schedule.iter().map(|(f, p, w)| format!("[{f},{p},{w}]")).collect::<Vec<_>>().join(",");
        oracles.push(format!("{{\"case\":{},\"rate\":{rate},\"output_words\":{output:?},\"state_words\":{states:?},\"parameter_words\":{parameters:?},\"division_mxcsr\":{flags:?},\"events\":[{events}]}}", json(&label)));
    }}
    write("edge-words", "oracle.json", format!("{{\"oracle\":\"independent handwritten one-operation x86 divss under 0x9fc0; arithmetic NaNs by class; all raw transport exact\",\"keys\":{keys:?},\"caller_modes\":{MODES:?},\"cases\":[{}]}}\n", oracles.join(",\n")));
    write("edge-words", "observations.json", format!("[{}]\n", observations.join(",\n")));
}

type Process = unsafe extern "C" fn(*mut u32, *const f32, *const BlockV1);
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}
struct Loaded(*mut c_void);
impl Loaded {
    unsafe fn open(path: &Path) -> Self {
        use std::os::windows::ffi::OsStrExt;
        let path = fs::canonicalize(path).unwrap(); let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = LoadLibraryW(wide.as_ptr()); assert!(!handle.is_null()); Self(handle)
    }
    unsafe fn process(&self) -> Process {
        let pointer = GetProcAddress(self.0, b"mq_process_v1\0".as_ptr().cast()); assert!(!pointer.is_null()); mem::transmute(pointer)
    }
}
impl Drop for Loaded { fn drop(&mut self) { unsafe { FreeLibrary(self.0); } } }

#[test]
fn raw_zero_max_and_checked_rejections_lifecycle_and_rate_boundaries_do_not_retain_cached_words() {
    let matrix = timeline(Literals::Interned); let mut reports = Vec::new();
    let mut minimal = plan("RawDivisionLifecycle", vec![Instruction::Parameter(0), Instruction::SampleRate,
        Instruction::Binary(Arithmetic::Div, 0, 1)], 2);
    minimal.state_initial = vec![0]; minimal.parameter_initial = vec![8000.0f32.to_bits()]; minimal.writes = vec![(0, 2)];
    let raw_matrix = Matrix::build(minimal, None, "lifecycle-raw", Literals::Interned);
    for (label, _, _, image) in &raw_matrix.images {
        let raw = unsafe { Loaded::open(&image.dll) }; let process = unsafe { raw.process() };
        let empty = BlockV1 { input: std::ptr::null(), output: std::ptr::null_mut(), frames: 0, sample_rate: f32::from_bits(0x7f801234) };
        for mode in MODES {
            let guard = CallerMode::install(mode); unsafe { process(std::ptr::null_mut(), std::ptr::null(), &empty); }
            let observed = mxcsr(); drop(guard); assert_eq!(observed, mode);
            reports.push(format!("{{\"label\":{},\"case\":\"raw-zero-null-storage\",\"caller_mxcsr\":{mode},\"observed_mxcsr\":{observed}}}", json(label)));
        }
        for in_place in [false, true] {
            let mut context = vec![SENTINEL; raw_matrix.plan.context_words() + 8];
            context[4..4 + raw_matrix.plan.context_words()].fill(0); context[4] = 0;
            let parameter = [8000.0f32]; let input = vec![0.0f32; 4096]; let mut output = vec![f32::from_bits(SENTINEL); 4104];
            if in_place { output[4..4100].fill(0.0); }
            let block = BlockV1 { input: if in_place { unsafe { output.as_ptr().add(4) } } else { input.as_ptr() },
                output: unsafe { output.as_mut_ptr().add(4) }, frames: 4096, sample_rate: 8000.0 };
            let guard = CallerMode::install(0x9fe5); unsafe { process(context.as_mut_ptr().add(4), parameter.as_ptr(), &block); }
            let observed = mxcsr(); drop(guard); assert_eq!(observed, 0x9fe5);
            assert!(context[..4].iter().chain(&context[4 + raw_matrix.plan.context_words()..]).all(|word| *word == SENTINEL));
            assert!(output[..4].iter().chain(&output[4100..]).all(|word| word.to_bits() == SENTINEL));
            assert_eq!(context[4], 0x3f800000);
            for sample in &output[4..4100] { assert_eq!(sample.to_bits(), 0x3f800000); }
            reports.push(format!("{{\"label\":{},\"case\":\"raw-max-canaries\",\"in_place\":{in_place},\"frames\":4096,\"state_words\":{:?},\"output_words\":{:?},\"observed_mxcsr\":{observed},\"canaries_intact\":true}}", json(label), &context[4..5], words(&output[4..4100])));
        }
    }
    for (label, _, _, image) in &matrix.images {
        let mut instance = unsafe { Instance::load_prepared(&image.dll, &matrix.plan, 8000.0, 8).unwrap() };
        for (case, input_len, frames, events, expected) in [
            ("length", 1usize, 2usize, vec![], ProcessError::InvalidBuffers),
            ("capacity", 9, 9, vec![], ProcessError::InvalidBuffers),
            ("index", 2, 2, vec![ParameterEvent { offset: 0, parameter: 1, value: 0.0 }], ProcessError::InvalidEvents),
            ("offset", 2, 2, vec![ParameterEvent { offset: 2, parameter: 0, value: 0.0 }], ProcessError::InvalidEvents),
            ("order", 2, 2, vec![ParameterEvent { offset: 1, parameter: 0, value: 0.0 }, ParameterEvent { offset: 0, parameter: 0, value: 0.0 }], ProcessError::InvalidEvents),
            ("event-capacity", 2, 2, vec![ParameterEvent { offset: 0, parameter: 0, value: 0.0 }; 1025], ProcessError::InvalidEvents),
            ("zero-event", 0, 0, vec![ParameterEvent { offset: 0, parameter: 0, value: 0.0 }], ProcessError::InvalidEvents),
        ] {
            let mut output = vec![f32::from_bits(SENTINEL); frames]; let input = vec![0.0; input_len];
            let old_state = instance.state().to_vec(); let old_params = words(instance.parameters());
            for caller in MODES {
                let guard = CallerMode::install(caller); let result = instance.process_events(&input, &mut output, &events);
                let observed = mxcsr(); drop(guard); assert_eq!(result, Err(expected)); assert_eq!(observed, caller);
                assert_eq!(instance.state(), old_state); assert_eq!(words(instance.parameters()), old_params); assert_eq!(words(&output), vec![SENTINEL; frames]);
                reports.push(format!("{{\"label\":{},\"case\":{},\"status\":{},\"caller_mxcsr\":{caller},\"observed_mxcsr\":{observed},\"state_words\":{old_state:?},\"parameter_words\":{old_params:?},\"output_words\":{:?}}}", json(label), json(case), json(&format!("{expected:?}")), words(&output)));
            }
        }
        for rate in RATES {
            instance.reprepare(rate as f32, 8).unwrap(); assert_eq!(instance.state(), matrix.plan.state_initial);
            assert_eq!(words(instance.parameters()), matrix.plan.parameter_initial);
            for divisor in [4u32, 2, 8] {
                // Integer rates are divisible by these powers of two, so the quotients are exact literal words.
                instance.parameters_mut()[0] = (rate / divisor) as f32; instance.reset();
                let old_parameter = words(instance.parameters());
                let guard = CallerMode::install(0x9fe5); instance.process(&[], &mut []).unwrap();
                let empty_mode = mxcsr(); drop(guard); assert_eq!(empty_mode, 0x9fe5);
                assert_eq!(instance.state(), matrix.plan.state_initial); assert_eq!(words(instance.parameters()), old_parameter);
                let mut output = [0.0; 2]; let guard = CallerMode::install(0x5f80);
                instance.process(&[0.0; 2], &mut output).unwrap(); let observed = mxcsr(); drop(guard); assert_eq!(observed, 0x5f80);
                let quotient = match divisor { 4 => 0x3e800000, 2 => 0x3f000000, _ => 0x3e000000 };
                let doubled = match divisor { 4 => 0x3f000000, 2 => 0x3f800000, _ => 0x3e800000 };
                assert_eq!(words(&output), vec![quotient, quotient]); assert_eq!(instance.state(), &[doubled, 2, 1]);
                let snapshot = (instance.state().to_vec(), words(instance.parameters())); assert!(instance.reprepare(7999.0, 8).is_err());
                assert_eq!(snapshot, (instance.state().to_vec(), words(instance.parameters())));
                reports.push(format!("{{\"label\":{},\"case\":\"lifecycle-rate\",\"rate\":{rate},\"divisor\":{divisor},\"output_words\":{:?},\"state_words\":{:?},\"parameter_words\":{:?},\"empty_mxcsr\":{empty_mode},\"observed_mxcsr\":{observed},\"invalid_reprepare_unchanged\":true}}", json(label), words(&output), instance.state(), words(instance.parameters())));
            }
        }
    }
    write("lifecycle", "observations.json", format!("[{}]\n", reports.join(",\n")));
}

fn poly_events() -> Vec<(u32, u32, u32)> {
    let mut events = Vec::new();
    for voice in 0..8 { events.extend([(0, voice * 4, 0x3f800000), (0, voice * 4 + 2, (110.0f32 + 55.0 * voice as f32).to_bits()), (0, voice * 4 + 3, 0x3f000000)]); }
    events.extend([(0, 32, 0), (0, 33, 0), (0, 34, 0x3f000000), (0, 35, 0), (0, 36, 0x3e800000),
        (4, 2, 440.0f32.to_bits()), (4, 2, 880.0f32.to_bits()), (7, 15, 0x3f400000), (12, 1, 0x3f800000)]);
    for voice in 1..8 { events.push((16, voice * 4 + 1, 0x3f800000)); }
    for voice in 0..8 { events.extend([(20, voice * 4, 0x40000000), (20, voice * 4 + 2, (220.0f32 + 55.0 * voice as f32).to_bits())]); }
    for voice in 0..8 { events.push((24, voice * 4 + 1, 0x40000000)); }
    events.push((31, 36, 0x3f000000)); events
}
#[test]
fn original_poly_eight_voice_o0_o3_baseline_candidate_and_complete_state_event_differential() {
    let p = compile(POLY, Some("Poly")).unwrap();
    assert_eq!((p.values.len(), p.state_initial.len(), p.parameter_initial.len()), (2049, 64, 37));
    let expected: Vec<usize> = vec![169, 425, 681, 937, 1193, 1449, 1705, 1961];
    assert_eq!(llvm::interval_division_values(&p).unwrap(), expected);
    for (voice, id) in expected.iter().enumerate() { match p.values[*id].instruction {
        Instruction::Binary(Arithmetic::Div, a, b) => {
            assert!(matches!(p.values[a].instruction, Instruction::Parameter(slot) if slot == 2 + voice * 4));
            assert!(matches!(p.values[b].instruction, Instruction::SampleRate));
        }, _ => panic!("wrong frozen Poly division node"),
    }}
    let matrix = Matrix::build(p, Some(POLY), "poly", Literals::Interned); let events = poly_events();
    let partitions: [&[usize]; 4] = [&[32], &[1; 32], &[0, 4, 0, 3, 5, 4, 4, 4, 7, 1, 0], &[3, 6, 2, 7, 5, 9]];
    let mut oracle_rows = Vec::new(); let mut observations = Vec::new();
    for rate in RATES {
        let mut evaluator = Evaluator::new(&matrix.plan); let mut output = Vec::new(); let mut states = Vec::new(); let mut parameters = Vec::new();
        for frame in 0..32 {
            for (offset, slot, word) in &events { if *offset == frame { evaluator.parameters_mut()[*slot as usize] = f32::from_bits(*word); } }
            output.push(evaluator.tick(&matrix.plan, 0.0, rate as f32).to_bits());
            states.push(words(evaluator.state())); parameters.push(words(evaluator.parameters_mut()));
        }
        assert!(output.iter().all(|word| word & 0x7fffffff < 0x7f800000)); assert!(output.iter().any(|word| word & 0x7fffffff != 0));
        observations.extend(trace(&matrix, rate, &[], &output, &states, &parameters, &events, &partitions, false, &[], "original-poly"));
        oracle_rows.push(format!("{{\"rate\":{rate},\"output_words\":{output:?},\"state_words\":{states:?},\"parameter_words\":{parameters:?}}}"));
    }
    let events = events.iter().map(|(f, p, w)| format!("[{f},{p},{w}]")).collect::<Vec<_>>().join(",");
    write("poly", "oracle.json", format!("{{\"oracle\":\"existing Plan evaluator and unchanged tick/baseline differential; not an independent numerical oracle\",\"expected_values\":{expected:?},\"events\":[{events}],\"caller_modes\":{MODES:?},\"rates\":[{}]}}\n", oracle_rows.join(",\n")));
    write("poly", "observations.json", format!("[{}]\n", observations.join(",\n")));
}
