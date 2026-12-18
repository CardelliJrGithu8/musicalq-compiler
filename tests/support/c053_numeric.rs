//! C053 exact dyadic source/reference and compile-only wrapper qualification.
//!
//! The oracle uses integers, is independent of Plan/reference/backend code, and
//! rejects values that cannot be represented exactly by a normal binary32 word.
//! Compilation below produces COFF only. It does not link, load, or execute any
//! generated arithmetic body; previous six-profile machine admission is separate.

use crate::{
    artifact::Backend,
    plan::{Arithmetic, Comparison, Instruction, Plan},
    public::{self, Layout},
    reference::Evaluator,
};
use std::{
    fmt::Write as _,
    fs::{self, OpenOptions},
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

const SOURCE: &str = include_str!("../../docs/development/C053/fixtures/dyadic.aud");
const PARTITIONS: [usize; 6] = [1, 2, 0, 3, 8, 3];
const FINAL_STATE: [u32; 2] = [0x3eff_0000, 0x3e80_0000];
const FINAL_REPORT: [u32; 4] = [1, 0x3f00_0000, 0x3e7e_0000, 0];
const FINAL_OUTPUT: u32 = 0x3e81_0000;

/// A reduced signed integer divided by 2^shift. This is intentionally not a
/// general floating-point model: every fixture operation remains small/exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dyadic {
    numerator: i64,
    shift: u32,
}

impl Dyadic {
    fn new(numerator: i64, shift: u32) -> Self {
        assert!(shift <= 256, "bounded oracle denominator");
        if numerator == 0 {
            return Self { numerator: 0, shift: 0 };
        }
        let reduce = numerator.unsigned_abs().trailing_zeros().min(shift);
        Self { numerator: numerator >> reduce, shift: shift - reduce }
    }

    fn aligned(self, shift: u32) -> i128 {
        assert!(shift >= self.shift && shift - self.shift < 64);
        i128::from(self.numerator) << (shift - self.shift)
    }

    fn add(self, other: Self) -> Self {
        let shift = self.shift.max(other.shift);
        let numerator = self.aligned(shift) + other.aligned(shift);
        Self::new(i64::try_from(numerator).expect("bounded oracle sum"), shift)
    }

    fn subtract(self, other: Self) -> Self {
        let shift = self.shift.max(other.shift);
        let numerator = self.aligned(shift) - other.aligned(shift);
        Self::new(i64::try_from(numerator).expect("bounded oracle difference"), shift)
    }

    fn half(self) -> Self {
        Self::new(self.numerator, self.shift.checked_add(1).expect("oracle shift"))
    }

    fn at_least(self, other: Self) -> bool {
        let shift = self.shift.max(other.shift);
        self.aligned(shift) >= other.aligned(shift)
    }

    fn exact_word(self) -> Result<u32, &'static str> {
        if self.numerator == 0 {
            return Ok(0); // All exact fixture cancellations use canonical +0.
        }
        let magnitude = self.numerator.unsigned_abs();
        let leading_bit = 63 - magnitude.leading_zeros();
        if leading_bit > 23 {
            return Err("oracle requires rounding");
        }
        let exponent = i64::from(leading_bit) - i64::from(self.shift);
        if !(-126..=127).contains(&exponent) {
            return Err("oracle is restricted to normal finite binary32");
        }
        let sign = if self.numerator < 0 { 1u32 << 31 } else { 0 };
        let fraction = (magnitude << (23 - leading_bit)) as u32 & 0x007f_ffff;
        Ok(sign | ((exponent + 127) as u32) << 23 | fraction)
    }

    fn word(self) -> u32 {
        self.exact_word().expect("fixture dyadic must be exactly representable")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    SequentialCommit,
    PostCommitReport,
    StaleReport,
    ResetAtBoundary,
    AddOutput,
    ClearZero,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FrameWords {
    output: u32,
    state: [u32; 2],
    report: [u32; 4],
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BlockWords {
    frames: usize,
    state: [u32; 2],
    report: [u32; 4],
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    frames: Vec<FrameWords>,
    blocks: Vec<BlockWords>,
}

struct IntegerOracle {
    left: Dyadic,
    right: Dyadic,
    report: [u32; 4],
}

impl IntegerOracle {
    fn new() -> Self {
        Self { left: Dyadic::new(1, 1), right: Dyadic::new(-1, 2), report: [0; 4] }
    }

    fn state(&self) -> [u32; 2] {
        [self.left.word(), self.right.word()]
    }

    fn block(&mut self, frames: usize, fault: Fault) -> Vec<FrameWords> {
        assert!(frames <= 17, "declared fixture frame bound");
        if fault == Fault::ResetAtBoundary {
            *self = Self::new();
        }
        if frames == 0 && fault == Fault::ClearZero {
            self.report = [0; 4];
        }
        let mut output = Vec::with_capacity(frames);
        for frame in 0..frames {
            let next_left = self.right.add(Dyadic::new(1, 2));
            let next_right = if fault == Fault::SequentialCommit {
                next_left.half()
            } else {
                self.left.half()
            };
            let complete = next_left.at_least(Dyadic::new(1, 1));
            let sample = if fault == Fault::AddOutput {
                self.left.add(self.right)
            } else {
                self.left.subtract(self.right)
            };
            let tokens = if fault == Fault::PostCommitReport {
                [next_left.word(), next_right.word()]
            } else {
                self.state()
            };
            if fault != Fault::StaleReport || frame == 0 {
                self.report = [1 | (u32::from(complete) << 1), tokens[0], tokens[1], 0];
            }
            // Both next values and the report were computed from incoming state.
            self.left = next_left;
            self.right = next_right;
            output.push(FrameWords { output: sample.word(), state: self.state(), report: self.report });
        }
        output
    }
}

fn integer_run(partitions: &[usize], fault: Fault) -> Run {
    assert_eq!(partitions.iter().sum::<usize>(), 17);
    let mut oracle = IntegerOracle::new();
    let mut result = Run { frames: Vec::new(), blocks: Vec::new() };
    for &frames in partitions {
        result.frames.extend(oracle.block(frames, fault));
        result.blocks.push(BlockWords { frames, state: oracle.state(), report: oracle.report });
    }
    result
}

fn fixture() -> (musicalqlang::ir::Program, Plan, Layout) {
    let program = musicalqlang::compile(SOURCE, None).expect("C053 fixture source");
    let plan = Plan::lower(&program).expect("C053 Plan");
    let layout = Layout::new(&program, &plan).expect("C053 Legacy layout");
    (program, plan, layout)
}

fn artifact_directory(name: &str) -> PathBuf {
    let base = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT")
        .expect("root-owned C053 artifact directory is required"));
    assert!(base.is_dir(), "root must provision the artifact parent");
    let destination = base.join(name);
    fs::create_dir(&destination).expect("fresh C053 artifact subdirectory");
    destination
}

fn save(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)
        .expect("preserve prior C053 artifact bytes");
    file.write_all(bytes.as_ref()).expect("write C053 evidence");
}

fn run_json(run: &Run) -> String {
    let mut text = String::from("{\n  \"frames\": [\n");
    for (index, frame) in run.frames.iter().enumerate() {
        writeln!(text, "    {{\"index\":{index},\"output\":{},\"state\":{:?},\"report\":{:?}}}{}",
            frame.output, frame.state, frame.report,
            if index + 1 == run.frames.len() { "" } else { "," }).unwrap();
    }
    text.push_str("  ],\n  \"blocks\": [\n");
    for (index, block) in run.blocks.iter().enumerate() {
        writeln!(text, "    {{\"index\":{index},\"frames\":{},\"state\":{:?},\"report\":{:?}}}{}",
            block.frames, block.state, block.report,
            if index + 1 == run.blocks.len() { "" } else { "," }).unwrap();
    }
    text.push_str("  ]\n}\n");
    text
}

#[test]
fn c053_integer_oracle_has_independent_literal_witnesses() {
    let run = integer_run(&[17], Fault::None);
    assert_eq!(run.frames.iter().take(4).map(|row| row.output).collect::<Vec<_>>(),
        [0x3f40_0000, 0xbe80_0000, 0x3f00_0000, 0]);
    for (index, frame) in run.frames.iter().enumerate() {
        assert_eq!(frame.report[0], if index % 2 == 0 { 1 } else { 3 });
        assert_eq!(frame.report[3], 0);
    }
    let final_frame = run.frames.last().unwrap();
    assert_eq!(final_frame.state, FINAL_STATE);
    assert_eq!(final_frame.report, FINAL_REPORT);
    assert_eq!(final_frame.output, FINAL_OUTPUT);

    assert_eq!(Dyadic::new(0, 0).exact_word(), Ok(0));
    assert_eq!(Dyadic::new(-1, 2).exact_word(), Ok(0xbe80_0000));
    assert_eq!(Dyadic::new(1, 126).exact_word(), Ok(0x0080_0000));
    assert_eq!(Dyadic::new(16_777_215, 0).exact_word(), Ok(0x4b7f_ffff));
    assert!(Dyadic::new(16_777_217, 0).exact_word().is_err());
    assert!(Dyadic::new(1, 127).exact_word().is_err());
    save(artifact_directory("oracle").join("literal-timeline.json"), run_json(&run));
}

fn reference_run(plan: &Plan, partitions: &[usize]) -> Run {
    let mut evaluator = Evaluator::new(plan);
    let mut result = Run { frames: Vec::new(), blocks: Vec::new() };
    for &frames in partitions {
        let before_state: Vec<_> = evaluator.state().iter().map(|word| word.to_bits()).collect();
        let before_report = evaluator.completion().words();
        for _ in 0..frames {
            let sample = evaluator.tick(plan, f32::from_bits(0), f32::from_bits(0x473b_8000));
            result.frames.push(FrameWords {
                output: sample.to_bits(),
                state: [evaluator.state()[0].to_bits(), evaluator.state()[1].to_bits()],
                report: evaluator.completion().words(),
            });
        }
        let state = [evaluator.state()[0].to_bits(), evaluator.state()[1].to_bits()];
        let report = evaluator.completion().words();
        if frames == 0 {
            assert_eq!(state.as_slice(), before_state.as_slice());
            assert_eq!(report, before_report);
        }
        result.blocks.push(BlockWords { frames, state, report });
    }
    result
}

#[test]
fn c053_reference_matches_exact_whole_and_partitioned_oracles() {
    let (_, plan, _) = fixture();
    let whole = integer_run(&[17], Fault::None);
    let partitioned = integer_run(&PARTITIONS, Fault::None);
    assert_eq!(whole.frames, partitioned.frames);
    assert_eq!(whole.blocks.last().unwrap().state, partitioned.blocks.last().unwrap().state);
    assert_eq!(whole.blocks.last().unwrap().report, partitioned.blocks.last().unwrap().report);
    assert_eq!(partitioned.blocks[2].state, partitioned.blocks[1].state);
    assert_eq!(partitioned.blocks[2].report, partitioned.blocks[1].report);
    let actual_whole = reference_run(&plan, &[17]);
    let actual_partitioned = reference_run(&plan, &PARTITIONS);
    assert_eq!(actual_whole, whole);
    assert_eq!(actual_partitioned, partitioned);
    let directory = artifact_directory("reference");
    save(directory.join("whole.json"), run_json(&actual_whole));
    save(directory.join("partitioned.json"), run_json(&actual_partitioned));
    save(directory.join("scope.json"),
        "{\"reference_frames\":34,\"partition_blocks\":6,\"zero_blocks\":1,\"generated_native_executions\":0}\n");
}

#[test]
fn c053_six_semantic_fault_controls_have_exact_counterexamples() {
    let expected = integer_run(&PARTITIONS, Fault::None);
    let directory = artifact_directory("controls");
    let cases = [
        ("sequential-commit", Fault::SequentialCommit, Some(0), None),
        ("postcommit-report", Fault::PostCommitReport, Some(0), None),
        ("stale-block-report", Fault::StaleReport, Some(2), None),
        ("reset-at-partition", Fault::ResetAtBoundary, Some(1), None),
        ("add-instead-of-subtract", Fault::AddOutput, Some(0), None),
        ("zero-clears-report", Fault::ClearZero, None, Some(2)),
    ];
    let mut summary = String::from("{\"modeled_controls\":6,\"generated_native_executions\":0,\"controls\":[\n");
    for (index, (name, fault, wanted_frame, wanted_block)) in cases.iter().enumerate() {
        let damaged = integer_run(&PARTITIONS, *fault);
        let first_frame = damaged.frames.iter().zip(&expected.frames).position(|(a, b)| a != b);
        let first_block = damaged.blocks.iter().zip(&expected.blocks).position(|(a, b)| a != b);
        assert_ne!(damaged, expected, "undetected control {name}");
        assert_eq!(first_frame, *wanted_frame, "first changed frame: {name}");
        if let Some(block) = wanted_block {
            assert_eq!(first_block, Some(*block), "first changed block: {name}");
        }
        let json_option = |value: Option<usize>| value.map_or_else(|| "null".into(), |n| n.to_string());
        writeln!(summary, "{{\"name\":\"{name}\",\"first_frame\":{},\"first_block\":{}}}{}",
            json_option(first_frame), json_option(first_block),
            if index + 1 == cases.len() { "" } else { "," }).unwrap();
        save(directory.join(format!("{name}.json")), run_json(&damaged));
    }
    summary.push_str("]}\n");
    save(directory.join("semantic-controls.json"), summary);
}

#[derive(Debug, PartialEq, Eq)]
enum Expression {
    State(usize),
    Word(u32),
    Add(Box<Self>, Box<Self>),
    Subtract(Box<Self>, Box<Self>),
    Multiply(Box<Self>, Box<Self>),
    AtLeast(Box<Self>, Box<Self>),
}

fn expression(plan: &Plan, index: usize) -> Expression {
    let child = |index| Box::new(expression(plan, index));
    match plan.values[index].instruction {
        Instruction::State(slot) => Expression::State(slot),
        Instruction::Constant(word) => Expression::Word(word),
        Instruction::Binary(Arithmetic::Add, a, b) => Expression::Add(child(a), child(b)),
        Instruction::Binary(Arithmetic::Sub, a, b) => Expression::Subtract(child(a), child(b)),
        Instruction::Binary(Arithmetic::Mul, a, b) => Expression::Multiply(child(a), child(b)),
        Instruction::Compare(Comparison::Ge, a, b) => Expression::AtLeast(child(a), child(b)),
        _ => panic!("C053 fixture contains an unassigned expression"),
    }
}

fn function<'a>(text: &'a str, signature: &str) -> &'a str {
    let start = text.find(signature).expect("exact IR function signature");
    let tail = &text[start..];
    &tail[..tail.find("\n}\n").expect("IR function end") + 3]
}

#[test]
fn c053_numeric_plan_layout_and_ir_preserve_capture_before_commits() {
    let (_, plan, layout) = fixture();
    assert_eq!(plan.state_initial, [0x3f00_0000, 0xbe80_0000]);
    assert_eq!(plan.parameter_initial, [0x3f80_0000, 0x4000_0000]);
    assert!(!plan.has_input);
    assert!(plan.tables.is_empty());
    let next_left = || Expression::Add(Box::new(Expression::State(1)), Box::new(Expression::Word(0x3e80_0000)));
    let next_right = Expression::Multiply(Box::new(Expression::State(0)), Box::new(Expression::Word(0x3f00_0000)));
    assert_eq!(plan.writes.len(), 2);
    assert_eq!(plan.writes[0].0, 0);
    assert_eq!(plan.writes[1].0, 1);
    assert_eq!(expression(&plan, plan.writes[0].1), next_left());
    assert_eq!(expression(&plan, plan.writes[1].1), next_right);
    assert_eq!(expression(&plan, plan.output),
        Expression::Subtract(Box::new(Expression::State(0)), Box::new(Expression::State(1))));
    let completion = plan.completion.unwrap();
    assert_eq!((completion.on_parameter, completion.off_parameter), (0, 1));
    assert_eq!(expression(&plan, completion.complete),
        Expression::AtLeast(Box::new(next_left()), Box::new(Expression::Word(0x3f00_0000))));
    assert_eq!(expression(&plan, completion.on_token), Expression::State(0));
    assert_eq!(expression(&plan, completion.off_token), Expression::State(1));
    assert_eq!(layout.state_bytes, 48);
    assert_eq!(layout.parameter_offset, 24);
    assert_eq!(layout.completion_offset(&plan), Some(32));

    let ir = public::emit_completion_legacy(&plan, &layout).expect("private Legacy composition");
    let body = function(&ir, "define internal void @mq_public_body_v1(");
    for operation in ["fadd", "fmul", "fsub", "fcmp"] {
        assert!(body.contains(&format!("@llvm.experimental.constrained.{operation}.f32(")));
    }
    let zero = body.find("%empty = icmp eq i32 %frames32, 0").unwrap();
    let mode = body.find("stmxcsr").unwrap();
    let report = body.find("%completion_bit =").unwrap();
    let last_report = body.find("store volatile i32 0, ptr %completion_ptr3").unwrap();
    let commit = body.find("%commit_dst").unwrap();
    assert!(zero < mode && mode < report && report < last_report && last_report < commit);
    assert!(body.contains("br i1 %empty, label %done, label %setup"));
    assert!(body.contains("ldmxcsr"));
    let process = function(&ir, "define i32 @aud_process(");
    assert!(process.find("br i1 %empty, label %done, label %buffers").unwrap()
        < process.find("call void @mq_public_body_v1").unwrap());
    assert!(process.find("store i32 %next1, ptr %pub1").unwrap()
        < process.find("%completion_src0 =").unwrap());
    let mut exports: Vec<_> = ir.lines().filter_map(|line| line.strip_prefix("define i32 @")
        .map(|line| line.split('(').next().unwrap())).collect();
    exports.sort();
    assert_eq!(exports, ["aud_completion_info_v1", "aud_completion_read_v1", "aud_prepare",
        "aud_process", "aud_query", "aud_release", "aud_reset", "aud_set_param"]);
    let directory = artifact_directory("ir");
    save(directory.join("wrapper.ll"), ir);
    save(directory.join("plan.txt"), plan.dump());
    save(directory.join("descriptor.bin"), crate::module::descriptor(&plan).unwrap());
    save(directory.join("layout.json"), format!(
        "{{\"state_bytes\":48,\"parameter_offset\":24,\"report_offset\":32,\"fingerprint\":{},\"context_words\":{},\"private_report_offset\":{},\"generated_native_executions\":0}}\n",
        layout.fingerprint, layout.context_words(&plan), plan.report_offset().unwrap()));
}

#[test]
fn c053_historical_factories_remain_closed_for_numeric_completion() {
    let (program, plan, layout) = fixture();
    assert!(public::emit_llvm(&plan, &layout).is_err());
    assert!(crate::llvm::emit(&plan).is_err());
    assert!(crate::native_public::encode(&plan, &layout).is_err());
    for alternate in [Layout::new_compact(&program, &plan).unwrap(), Layout::new_ssa(&program, &plan).unwrap()] {
        assert!(public::emit_completion_legacy(&plan, &alternate).is_err());
    }
    let directory = artifact_directory("closed");
    for backend in [Backend::Llvm, Backend::Native] {
        let output = directory.join(backend.name());
        assert!(public::build(&program, backend, &output, 3).is_err());
        assert!(!output.exists());
        assert!(public::build_with_events(&program, backend, &output, 3).is_err());
        assert!(!output.exists());
    }
    save(directory.join("scope.json"),
        "{\"ordinary_factories_closed\":true,\"alternate_storage_closed\":true,\"generated_native_executions\":0}\n");
}

fn tool_command(directory: &Path, stage: &str, tool: &str, args: &[String]) -> Vec<u8> {
    let executable = crate::artifact::tool(tool);
    let mut command_record = format!("tool={executable:?}\n");
    for (index, argument) in args.iter().enumerate() {
        writeln!(command_record, "argv[{index}]={argument:?}").unwrap();
    }
    command_record.push_str("removed_env=CCC_OVERRIDE_OPTIONS,LINK,_LINK_\n");
    save(directory.join(format!("{stage}.command.txt")), command_record);
    let output = Command::new(&executable).args(args)
        .env_remove("CCC_OVERRIDE_OPTIONS").env_remove("LINK").env_remove("_LINK_")
        .output().expect("root-pinned LLVM tool invocation");
    save(directory.join(format!("{stage}.stdout")), &output.stdout);
    save(directory.join(format!("{stage}.stderr")), &output.stderr);
    save(directory.join(format!("{stage}.status.txt")), format!("{}\n", output.status));
    assert!(output.status.success(), "{tool}: {}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

#[test]
fn c053_two_arithmetic_wrapper_objects_compile_without_generated_execution() {
    let (_, plan, layout) = fixture();
    let ir = public::emit_completion_legacy(&plan, &layout).unwrap();
    let directory = artifact_directory("objects");
    for optimization in [0, 3] {
        let output = directory.join(format!("llvm-{optimization}"));
        fs::create_dir(&output).expect("fresh optimization artifact directory");
        let source = output.join("wrapper.ll");
        let object = output.join("wrapper.obj");
        save(&source, &ir);
        tool_command(&output, "compile", "clang", &[
            "--target=x86_64-pc-windows-msvc".into(), "-march=x86-64".into(),
            "-ffp-contract=off".into(), "-fomit-frame-pointer".into(),
            format!("-O{optimization}"), "-mno-incremental-linker-compatible".into(),
            "-x".into(), "ir".into(), "-c".into(), source.display().to_string(),
            "-o".into(), object.display().to_string(),
        ]);
        let bytes = fs::read(&object).expect("compiled wrapper COFF");
        assert!(bytes.len() >= 20);
        assert_eq!(&bytes[..2], &[0x64, 0x86]);
        assert_eq!(&bytes[4..8], &[0, 0, 0, 0]);
        let listing = tool_command(&output, "disassembly", "llvm-objdump", &[
            "-d".into(), "--x86-asm-syntax=intel".into(), object.display().to_string(),
        ]);
        save(output.join("wrapper.disassembly.txt"), &listing);
        let unwind = tool_command(&output, "unwind-symbols", "llvm-readobj", &[
            "--unwind".into(), "--symbols".into(), object.display().to_string(),
        ]);
        save(output.join("wrapper.unwind-symbols.txt"), unwind);
        let diagnostics = public::object_diagnostics(&bytes,
            &String::from_utf8(listing).expect("LLVM disassembly UTF-8"), layout.frame_bytes);
        save(output.join("wrapper.diagnostics.json"), diagnostics);
        save(output.join("scope.json"),
            "{\"compile_only\":true,\"linked\":false,\"loaded\":false,\"generated_native_executions\":0,\"machine_admission\":false}\n");
    }
}
