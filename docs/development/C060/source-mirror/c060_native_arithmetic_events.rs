//! C060 private Native completion events: source/COFF/assembler checks only.
//! No generated function is linked, loaded, interpreted, or executed here.
//! The closed assembly checker covers selected control/data ordering; it is
//! deliberately not an independent raw machine-code admission proof.

use crate::{
    artifact::{self, Backend}, completion_queries, module,
    native_public::{self, Function, PublicEncoding},
    plan::{Arithmetic, Comparison, Instruction, Plan}, public::{self, Layout},
};
use std::{fmt::Write as _, fs::{self, OpenOptions}, io::Write as _,
          path::{Path, PathBuf}, process::Command};

#[path = "c060_oracle.rs"]
mod oracle;
const SOURCE: &str = oracle::SOURCE;
const DYADIC: &str = include_str!("../../docs/development/C053/fixtures/dyadic.aud");
const LATCHED: &str = include_str!("../../docs/development/C035/fixtures/latched.aud");
const NONE: &str = include_str!("../../examples/cooperation_effect.aud");
const EXPORTS: [&str; 10] = [
    "aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process",
    "aud_query_events", "aud_process_events", "aud_completion_info_v1", "aud_completion_read_v1",
];
fn fixture(source: &str) -> (musicalqlang::ir::Program, Plan, Layout) {
    let program = musicalqlang::compile(source, None).expect("frozen frontend source");
    let plan = Plan::lower(&program).expect("source-derived Plan");
    let layout = Layout::new(&program, &plan).expect("certified Legacy layout");
    (program, plan, layout)
}

fn output(name: &str) -> PathBuf {
    let parent = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT")
        .expect("root must provide the fresh C060 test parent"));
    assert!(parent.is_absolute() && parent.is_dir());
    let path = parent.join(name);
    fs::create_dir(&path).expect("each C060 test owns one fresh directory");
    path
}

fn external(variable: &str) -> PathBuf {
    let path = PathBuf::from(std::env::var_os(variable)
        .unwrap_or_else(|| panic!("root-pinned {variable} required")));
    assert!(path.is_absolute() && path.is_dir());
    path
}

fn save(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)
        .expect("never replace an earlier C060 observation");
    file.write_all(bytes.as_ref()).unwrap();
    file.flush().unwrap();
    file.sync_all().unwrap();
}

fn function<'a>(encoding: &'a PublicEncoding, name: &str) -> &'a Function {
    encoding.functions.iter().find(|item| item.name == name).expect("required function")
}

fn preserve_complete(directory: &Path, label: &str, encoded: &PublicEncoding,
                     variable: &str, stem: &str) {
    let baseline = external(variable);
    let fresh = directory.join(label);
    fs::create_dir(&fresh).unwrap();
    for (extension, bytes) in [("bin", encoded.bytes.as_slice()),
        ("obj", encoded.object.as_slice()), ("s", encoded.assembly.as_bytes())] {
        let name = format!("{stem}.{extension}");
        assert_eq!(bytes, fs::read(baseline.join(&name)).unwrap(),
                   "{label}: complete {extension} without normalization");
        // Retain the fresh side too, allowing independent file-only comparison.
        save(fresh.join(name), bytes);
    }
}

fn shape(encoding: &PublicEncoding, ordinary: &PublicEncoding) {
    assert_eq!(encoding.functions.iter().map(|item| item.name).collect::<Vec<_>>(), EXPORTS);
    assert_eq!(encoding.stack_bytes, 184);
    let mut frontier = 0;
    for item in &encoding.functions {
        assert_eq!(item.start, frontier);
        assert!(item.end > item.start);
        let frame = match item.name { "aud_process" => 152, "aud_process_events" => 184, _ => 0 };
        assert_eq!(item.stack_bytes, frame);
        if frame == 0 {
            assert_eq!(item.prolog_bytes, 0);
            assert!(item.epilog_start.is_none());
        } else {
            assert!(frame < 4096 && frame % 16 == 8);
            assert_eq!(item.prolog_bytes, 7);
            let at = item.start as usize;
            assert_eq!(&encoding.bytes[at..at + 3], &[0x48, 0x81, 0xec]);
            assert_eq!(u32_at(&encoding.bytes, at + 3), frame as u32);
            let epilog = item.epilog_start.expect("single framed epilog") as usize;
            assert_eq!(&encoding.bytes[epilog..epilog + 3], &[0x48, 0x81, 0xc4]);
            assert_eq!(u32_at(&encoding.bytes, epilog + 3), frame as u32);
            assert_eq!(epilog + 8, item.end as usize);
            assert_eq!(encoding.bytes[item.end as usize - 1], 0xc3);
        }
        frontier = item.end;
    }
    assert_eq!(frontier as usize, encoding.bytes.len());
    // Adding event functions must preserve each of the six existing functions.
    let ordinary_end = function(ordinary, "aud_process").end as usize;
    assert_eq!(&encoding.bytes[..ordinary_end], &ordinary.bytes[..ordinary_end]);
    for (old, new) in ordinary.functions.iter().take(6).zip(&encoding.functions) {
        assert_eq!((old.name, old.start, old.end, old.prolog_bytes, old.stack_bytes, old.epilog_start),
                   (new.name, new.start, new.end, new.prolog_bytes, new.stack_bytes, new.epilog_start));
    }
}

#[test]
fn c060_literal_source_layout_ten_exports_and_oracle_contract() {
    let (_, plan, layout) = fixture(SOURCE);
    assert_eq!(plan.name, "EventDyadicCompletion");
    assert!(!plan.has_input && plan.tables.is_empty());
    assert_eq!(plan.state_initial, [0x3f00_0000, 0xbe80_0000]);
    assert_eq!(plan.parameter_initial, [0x3e80_0000, 0x3f00_0000]);
    assert_eq!(plan.values.len(), 9);
    for (index, slot) in [(0, 0), (1, 1)] {
        assert!(matches!(plan.values[index].instruction, Instruction::State(value) if value == slot));
    }
    for (index, slot) in [(2, 0), (3, 1)] {
        assert!(matches!(plan.values[index].instruction, Instruction::Parameter(value) if value == slot));
    }
    assert!(matches!(plan.values[4].instruction, Instruction::Binary(Arithmetic::Add, 1, 2)));
    assert!(matches!(plan.values[5].instruction, Instruction::Binary(Arithmetic::Mul, 0, 3)));
    assert!(matches!(plan.values[6].instruction, Instruction::Constant(0x3f00_0000)));
    assert!(matches!(plan.values[7].instruction, Instruction::Compare(Comparison::Ge, 4, 6)));
    assert!(matches!(plan.values[8].instruction, Instruction::Binary(Arithmetic::Sub, 0, 1)));
    assert_eq!(plan.writes, [(0, 4), (1, 5)]);
    assert_eq!(plan.output, 8);
    let observation = plan.completion.unwrap();
    assert_eq!((observation.complete, observation.on_token, observation.off_token,
                observation.on_parameter, observation.off_parameter), (7, 0, 1, 0, 1));
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.fingerprint), (48, 24, 12_978_812));
    assert_eq!(layout.completion_offset(&plan), Some(32));
    assert_eq!((plan.saved_mode_offset(), plan.mode_offset(), plan.report_offset()), (44, 48, Some(52)));
    assert_eq!((layout.context_words(&plan), layout.frame_bytes), (17, 152));
    let ordinary = native_public::encode_completion_legacy(&plan, &layout).unwrap();
    let encoded = native_public::encode_completion_legacy_events(&plan, &layout).unwrap();
    shape(&encoded, &ordinary);
    let queries = completion_queries::native(&plan, &layout).unwrap();
    let query_start = function(&encoded, "aud_completion_info_v1").start as usize;
    assert_eq!(&encoded.bytes[query_start..], queries.bytes.as_slice());
    for leaf in &queries.functions {
        let item = function(&encoded, leaf.name);
        assert_eq!(&encoded.bytes[item.start as usize..item.end as usize], &queries.bytes[leaf.start..leaf.end]);
    }
    // The independent integer model checks its frozen literal timeline and faults.
    // It does not inspect or evaluate any generated compiler instruction.
    let contract = oracle::verify_contract();
    let directory = output("c060-contract");
    save(directory.join("source.aud"), SOURCE);
    save(directory.join("descriptor.bin"), module::descriptor(&plan).unwrap());
    save(directory.join("plan.txt"), plan.dump());
    save(directory.join("oracle-contract.json"), contract);
    save(directory.join("layout.json"), "{\"state_bytes\":48,\"parameter_offset\":24,\"public_report_offset\":32,\"fingerprint\":12978812,\"context_words\":17,\"private_report_offset\":52,\"saved_mode_offset\":44,\"mode_offset\":48,\"ordinary_frame\":152,\"event_frame\":184}\n");
    save(directory.join("scope.json"), "{\"compile_only\":true,\"independent_oracle_contract_checked\":true,\"generated_code_evaluated_by_oracle\":false,\"machine_admission\":false,\"generated_native_executions\":0}\n");
}
// Normalize only assembler width annotations and whitespace, retaining every
// instruction, operand, branch target and label in the selected function.
fn event_lines(assembly: &str) -> Option<Vec<String>> {
    let start = assembly.find("aud_process_events:\n")? + "aud_process_events:\n".len();
    let rest = &assembly[start..];
    let end = rest.find(".seh_endproc")?;
    Some(rest[..end].lines().map(|line| line.replace("{disp32} ", "").trim().to_owned())
        .filter(|line| !line.is_empty() && !line.starts_with(".seh_")).collect())
}

fn span<'a>(lines: &'a [String], begin: &str, end: &str) -> Option<&'a [String]> {
    let first = lines.iter().position(|line| line == begin)?;
    let last = lines.iter().position(|line| line == end)?;
    if first < last { Some(&lines[first + 1..last]) } else { None }
}

fn exact(lines: &[String], wanted: &str) -> bool {
    let expected: Vec<_> = wanted.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    lines.iter().map(String::as_str).eq(expected)
}

fn contains(lines: &[String], wanted: &str) -> bool {
    let expected: Vec<_> = wanted.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    !expected.is_empty() && lines.windows(expected.len()).any(|window|
        window.iter().map(String::as_str).eq(expected.iter().copied()))
}

fn memory_store(line: &str) -> bool {
    (line.starts_with("mov ") || line.starts_with("movss "))
        && line.split(',').next().is_some_and(|operand| operand.contains("ptr ["))
}

const TICK: &str = "
movss xmm0, dword ptr [rcx + 0]
movss dword ptr [rcx + 8], xmm0
movss xmm0, dword ptr [rcx + 4]
movss dword ptr [rcx + 12], xmm0
movss xmm0, dword ptr [rdx + 0]
movss dword ptr [rcx + 16], xmm0
movss xmm0, dword ptr [rdx + 4]
movss dword ptr [rcx + 20], xmm0
movss xmm0, dword ptr [rcx + 12]
movss xmm1, dword ptr [rcx + 16]
addss xmm0, xmm1
movss dword ptr [rcx + 24], xmm0
movss xmm0, dword ptr [rcx + 8]
movss xmm1, dword ptr [rcx + 20]
mulss xmm0, xmm1
movss dword ptr [rcx + 28], xmm0
mov dword ptr [rcx + 32], 1056964608
movss xmm0, dword ptr [rcx + 32]
movss xmm1, dword ptr [rcx + 24]
cmpss xmm0, xmm1, 2
movd eax, xmm0
and eax, 1
mov dword ptr [rcx + 36], eax
movss xmm0, dword ptr [rcx + 8]
movss xmm1, dword ptr [rcx + 12]
subss xmm0, xmm1
movss dword ptr [rcx + 40], xmm0
mov eax, dword ptr [rcx + 36]
shl eax, 1
or eax, 1
mov dword ptr [rcx + 52], eax
mov eax, dword ptr [rcx + 8]
mov dword ptr [rcx + 56], eax
mov eax, dword ptr [rcx + 12]
mov dword ptr [rcx + 60], eax
mov dword ptr [rcx + 64], 0
movss xmm0, dword ptr [rcx + 24]
movss dword ptr [rcx + 0], xmm0
movss xmm0, dword ptr [rcx + 28]
movss dword ptr [rcx + 4], xmm0
movss xmm0, dword ptr [rcx + 40]
movss dword ptr [r10 + 0], xmm0
";

const PUBLICATION: &str = "
ldmxcsr dword ptr [rcx + 44]
mov eax, dword ptr [rcx + 0]
mov dword ptr [r8 + 16], eax
mov eax, dword ptr [rcx + 4]
mov dword ptr [r8 + 20], eax
mov eax, dword ptr [rcx + 52]
mov dword ptr [r8 + 32], eax
mov eax, dword ptr [rcx + 56]
mov dword ptr [r8 + 36], eax
mov eax, dword ptr [rcx + 60]
mov dword ptr [r8 + 40], eax
mov eax, dword ptr [rcx + 64]
mov dword ptr [r8 + 44], eax
";
fn event_contract(lines: &[String]) -> bool {
    let label = |suffix: &str| format!(".Laud_process_events_{suffix}:");
    let Some(validate) = lines.iter().position(|line| line == &label("validate_events")) else { return false };
    let Some(valid) = lines.iter().position(|line| line == &label("events_valid")) else { return false };
    let Some(buffers) = lines.iter().position(|line| line == &label("buffers_valid")) else { return false };
    if !(validate < valid && valid < buffers) { return false; }
    // Every preflight path precedes event writes, private FP scope and output.
    if lines[..buffers].iter().any(|line| (memory_store(line) && !line.contains("ptr [rsp +"))
        || line.starts_with("stmxcsr") || line.starts_with("ldmxcsr")) { return false; }
    if !contains(&lines[..validate], "mov r10, qword ptr [rsp + 224]\nmov qword ptr [rsp + 56], r10\nmov r10d, dword ptr [rsp + 232]\nmov dword ptr [rsp + 64], r10d") { return false; }
    if !contains(&lines[..validate], "mov r10d, dword ptr [rsp + 64]\ncmp r10d, 4096\nja .Laud_process_events_badevents\ncmp r10d, 0\nje .Laud_process_events_events_valid\ncmp r9d, 0\nje .Laud_process_events_badevents") { return false; }
    if !exact(&lines[validate + 1..valid], "mov eax, dword ptr [r10 + 0]\ncmp eax, r9d\njae .Laud_process_events_badevents\ncmp eax, dword ptr [rsp + 80]\njb .Laud_process_events_badevents\nmov dword ptr [rsp + 80], eax\nmov eax, dword ptr [r10 + 4]\ncmp eax, 2\njae .Laud_process_events_badevents\nadd r10, 12\ndec r11d\njne .Laud_process_events_validate_events") { return false; }
    if !contains(&lines[valid + 1..buffers], "cmp r9d, 0\nje .Laud_process_events_success") { return false; }
    let Some(setup) = span(lines, &label("buffers_valid"), &label("frame_loop")) else { return false };
    if !exact(setup, "mov eax, dword ptr [rcx + 16]\nmov dword ptr [rsp + 96], eax\nmov eax, dword ptr [rcx + 20]\nmov dword ptr [rsp + 100], eax\nmov r8, qword ptr [rsp + 0]\nlea rdx, qword ptr [r8 + 24]\nlea rcx, qword ptr [rsp + 96]\nmovss xmm3, dword ptr [r8 + 8]\nmov dword ptr [rsp + 72], 0\nmov dword ptr [rsp + 80], 0\nstmxcsr dword ptr [rcx + 44]\nmov dword ptr [rcx + 48], 40896\nldmxcsr dword ptr [rcx + 48]") { return false; }
    let Some(empty_frame) = span(lines, &label("frame_loop"), &label("apply_events")) else { return false };
    if !empty_frame.is_empty() { return false; }
    let Some(apply) = span(lines, &label("apply_events"), &label("advance_event")) else { return false };
    if !exact(apply, "mov r10d, dword ptr [rsp + 72]\ncmp r10d, dword ptr [rsp + 64]\njae .Laud_process_events_tick\nmov eax, r10d\nimul rax, rax, 12\nmov r9, qword ptr [rsp + 56]\nadd r9, rax\nmov r11d, dword ptr [rsp + 80]\nmov eax, dword ptr [r9 + 0]\ncmp eax, r11d\nja .Laud_process_events_tick\njb .Laud_process_events_advance_event\nmov eax, dword ptr [r9 + 4]\ncmp eax, 2\njae .Laud_process_events_advance_event\nmov r10d, dword ptr [r9 + 8]\nshl rax, 2\nadd rax, rdx\nmov dword ptr [rax + 0], r10d") { return false; }
    let Some(advance) = span(lines, &label("advance_event"), &label("tick")) else { return false };
    if !exact(advance, "mov eax, dword ptr [rsp + 72]\nadd eax, 1\nmov dword ptr [rsp + 72], eax\njmp .Laud_process_events_apply_events") { return false; }
    let Some(tick) = span(lines, &label("tick"), &label("success")) else { return false };
    let wanted = format!("mov r9, qword ptr [rsp + 8]\nmov r10, qword ptr [rsp + 16]\n{TICK}add r10, 4\nmov qword ptr [rsp + 16], r10\nmov eax, dword ptr [rsp + 80]\nadd eax, 1\nmov dword ptr [rsp + 80], eax\ncmp eax, dword ptr [rsp + 24]\njb .Laud_process_events_frame_loop\n{PUBLICATION}");
    if !exact(tick, &wanted) { return false; }
    let Some(success) = lines.iter().position(|line| line == &label("success")) else { return false };
    exact(&lines[success + 1..], "mov eax, 0\njmp .Laud_process_events_return\n.Laud_process_events_badstate:\nmov eax, 1\njmp .Laud_process_events_return\n.Laud_process_events_badframes:\nmov eax, 2\njmp .Laud_process_events_return\n.Laud_process_events_badevents:\nmov eax, 4\njmp .Laud_process_events_return\n.Laud_process_events_badbuffers:\nmov eax, 3\n.Laud_process_events_return:\nadd rsp, 184\nret")
}

fn replace_once(text: &str, before: &str, after: &str) -> String {
    assert_eq!(text.matches(before).count(), 1, "control must alter exactly one selected sequence: {before}");
    text.replacen(before, after, 1)
}

#[test]
fn c060_event_preflight_capture_and_publication_structure_controls() {
    let (_, plan, layout) = fixture(SOURCE);
    let encoded = native_public::encode_completion_legacy_events(&plan, &layout).unwrap();
    let lines = event_lines(&encoded.assembly).expect("complete event function");
    assert!(event_contract(&lines), "source structure must satisfy the independent selected contract");
    let original = lines.join("\n");
    let specifications = [
        ("missing-whole-list-preflight-loop", "jne .Laud_process_events_validate_events", "nop"),
        ("offset-equal-frames-admitted", "cmp eax, r9d\njae .Laud_process_events_badevents", "cmp eax, r9d\nja .Laud_process_events_badevents"),
        ("descending-event-order-admitted", "cmp eax, dword ptr [rsp + 80]\njb .Laud_process_events_badevents", "cmp eax, dword ptr [rsp + 80]\njae .Laud_process_events_badevents"),
        ("same-frame-events-skipped", "cmp eax, r11d\nja .Laud_process_events_tick", "cmp eax, r11d\njae .Laud_process_events_tick"),
        ("event-index-used-as-raw-value", "mov r10d, dword ptr [r9 + 8]", "mov r10d, dword ptr [r9 + 4]"),
        ("event-cursor-skips-next-record", "mov eax, dword ptr [rsp + 72]\nadd eax, 1", "mov eax, dword ptr [rsp + 72]\nadd eax, 2"),
        ("parameter-read-uses-first-instead-of-second", "movss xmm0, dword ptr [rdx + 4]", "movss xmm0, dword ptr [rdx + 0]"),
        ("add-replaced-by-subtract", "addss xmm0, xmm1", "subss xmm0, xmm1"),
        ("multiply-replaced-by-add", "mulss xmm0, xmm1", "addss xmm0, xmm1"),
        ("inclusive-boundary-replaced-by-strict", "cmpss xmm0, xmm1, 2", "cmpss xmm0, xmm1, 1"),
        ("next-state-used-instead-of-incoming-token", "mov eax, dword ptr [rcx + 8]\nmov dword ptr [rcx + 56], eax", "mov eax, dword ptr [rcx + 24]\nmov dword ptr [rcx + 56], eax"),
        ("reserved-report-store-omitted", "mov dword ptr [rcx + 64], 0", "nop"),
        ("configured-mode-restored-instead-of-caller", "ldmxcsr dword ptr [rcx + 44]", "ldmxcsr dword ptr [rcx + 48]"),
        ("zero-executes-uninitialized-body", "cmp r9d, 0\nje .Laud_process_events_success", "cmp r9d, 0\njne .Laud_process_events_success"),
    ];
    let directory = output("c060-structure");
    let mut inventory = String::from("source controls only; none assembled, linked or executed\n");
    for (label, before, after) in specifications {
        let changed = replace_once(&original, before, after);
        assert!(!event_contract(&changed.lines().map(str::to_owned).collect::<Vec<_>>()), "admitted {label}");
        writeln!(inventory, "{label}: rejected").unwrap();
        save(directory.join(format!("{label}.s.txt")), changed);
    }
    let capture = "mov eax, dword ptr [rcx + 8]\nmov dword ptr [rcx + 56], eax";
    let commit = "movss xmm0, dword ptr [rcx + 24]\nmovss dword ptr [rcx + 0], xmm0";
    let swapped = replace_once(&replace_once(&replace_once(&original, capture, "C060_TEMP"), commit, capture), "C060_TEMP", commit);
    assert!(!event_contract(&swapped.lines().map(str::to_owned).collect::<Vec<_>>()));
    save(directory.join("state-commit-before-token-capture.s.txt"), swapped);
    inventory.push_str("state-commit-before-token-capture: rejected; structural ordering control, no claim that final words differ\n");
    let state = "mov eax, dword ptr [rcx + 0]\nmov dword ptr [r8 + 16], eax";
    let report = "mov eax, dword ptr [rcx + 52]\nmov dword ptr [r8 + 32], eax";
    let swapped = replace_once(&replace_once(&replace_once(&original, state, "C060_TEMP"), report, state), "C060_TEMP", report);
    assert!(!event_contract(&swapped.lines().map(str::to_owned).collect::<Vec<_>>()));
    save(directory.join("report-published-before-state.s.txt"), swapped);
    inventory.push_str("report-published-before-state: rejected; final stores otherwise preserved\n");
    save(directory.join("accepted-event-function.s.txt"), original);
    save(directory.join("controls.txt"), inventory);
    save(directory.join("scope.json"), "{\"selected_assembly_structure\":true,\"damaged_text_controls\":16,\"full_machine_proof\":false,\"modeled_event_execution\":false,\"generated_native_executions\":0}\n");
}

#[test]
fn c060_private_refusals_and_complete_historical_bytes() {
    let (program, plan, layout) = fixture(SOURCE);
    let directory = output("c060-preservation");
    let mut refusals = 0;
    for alternate in [Layout::new_compact(&program, &plan).unwrap(), Layout::new_ssa(&program, &plan).unwrap()] {
        assert!(native_public::encode_completion_legacy_events(&plan, &alternate).is_err()); refusals += 1;
    }
    for field in 0..4 {
        let mut changed = layout.clone();
        match field { 0 => changed.fingerprint ^= 1, 1 => changed.state_bytes -= 4,
                      2 => changed.parameter_offset += 4, 3 => changed.frame_bytes += 16, _ => unreachable!() }
        assert!(native_public::encode_completion_legacy_events(&plan, &changed).is_err()); refusals += 1;
    }
    let mut changed = plan.clone();
    let observation = changed.completion.as_mut().unwrap();
    std::mem::swap(&mut observation.on_token, &mut observation.off_token);
    changed.verify().unwrap();
    assert!(native_public::encode_completion_legacy_events(&changed, &layout).is_err()); refusals += 1;
    let input_source = SOURCE.replace("output y:sample;", "input x:sample; output y:sample;");
    assert_ne!(input_source, SOURCE);
    let (_, input_plan, input_layout) = fixture(&input_source);
    assert!(native_public::encode_completion_legacy_events(&input_plan, &input_layout).is_err()); refusals += 1;
    let mut table_program = program.clone();
    table_program.tables.push(musicalqlang::ir::TableResource { id: 0, name: "unused".into(), elements: vec![0] });
    let table_plan = Plan::lower(&table_program).unwrap();
    let table_layout = Layout::new(&table_program, &table_plan).unwrap();
    assert!(native_public::encode_completion_legacy_events(&table_plan, &table_layout).is_err()); refusals += 1;
    let (_, none_plan, none_layout) = fixture(NONE);
    assert!(none_plan.completion.is_none());
    assert!(native_public::encode_completion_legacy_events(&none_plan, &none_layout).is_err()); refusals += 1;
    assert!(native_public::encode_with_events(&plan, &layout).is_err()); refusals += 1;
    assert!(public::emit_llvm(&plan, &layout).is_err()); refusals += 1;
    assert!(crate::public_events::emit(&plan, &layout, String::new(), false).is_err()); refusals += 1;
    for backend in [Backend::Native, Backend::Llvm, Backend::NativeAllocated] {
        let destination = directory.join(format!("closed-{}", backend.name()));
        assert!(public::build_with_events(&program, backend, &destination, 3).is_err());
        assert!(!destination.exists(), "public factory refuses before files/tools"); refusals += 1;
    }
    for (label, encoded, variable) in [
        ("none-ordinary", native_public::encode(&none_plan, &none_layout).unwrap(), "C060_NONE_ORDINARY_ROOT"),
        ("none-events", native_public::encode_with_events(&none_plan, &none_layout).unwrap(), "C060_NONE_EVENTS_ROOT"),
    ] {
        preserve_complete(&directory, label, &encoded, variable, "original");
    }
    let (_, dyadic, dyadic_layout) = fixture(DYADIC);
    let encoded = native_public::encode_completion_legacy(&dyadic, &dyadic_layout).unwrap();
    preserve_complete(&directory, "c055-ordinary", &encoded, "C060_C055_ORDINARY_ROOT", "wrapper");
    let (_, latched, latched_layout) = fixture(LATCHED);
    let encoded = native_public::encode_completion_legacy_events(&latched, &latched_layout).unwrap();
    preserve_complete(&directory, "c057-events", &encoded, "C060_C057_EVENTS_ROOT", "wrapper");
    assert_eq!(refusals, 16);
    save(directory.join("scope.json"), format!("{{\"refusals\":{refusals},\"complete_none_files_equal\":6,\"complete_c055_ordinary_files_equal\":3,\"complete_c057_event_files_equal\":3,\"normalization\":false,\"old_models_replayed\":false,\"generated_native_executions\":0}}\n"));
}

fn u16_at(bytes: &[u8], at: usize) -> u16 { u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()) }
fn u32_at(bytes: &[u8], at: usize) -> u32 { u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) }
fn cstring(bytes: &[u8]) -> String {
    String::from_utf8(bytes[..bytes.iter().position(|value| *value == 0).unwrap_or(bytes.len())].to_vec()).unwrap()
}
struct Section<'a> { name: String, bytes: &'a [u8], relocations: &'a [u8] }
struct Symbol { name: String, value: u32, section: i16, kind: u16, storage: u8 }
struct Coff<'a> { sections: Vec<Section<'a>>, symbols: Vec<Option<Symbol>> }
impl<'a> Coff<'a> {
    fn parse(bytes: &'a [u8]) -> Self {
        assert_eq!(u16_at(bytes, 0), 0x8664);
        assert_eq!(u16_at(bytes, 16), 0);
        let symbol_start = u32_at(bytes, 8) as usize;
        let symbol_count = u32_at(bytes, 12) as usize;
        let strings_start = symbol_start + symbol_count * 18;
        let strings_len = u32_at(bytes, strings_start) as usize;
        let strings = &bytes[strings_start..strings_start + strings_len];
        let mut sections = Vec::new();
        for index in 0..u16_at(bytes, 2) as usize {
            let at = 20 + index * 40;
            let start = u32_at(bytes, at + 20) as usize;
            let size = u32_at(bytes, at + 16) as usize;
            let relocation_start = u32_at(bytes, at + 24) as usize;
            let relocation_bytes = u16_at(bytes, at + 32) as usize * 10;
            sections.push(Section { name: cstring(&bytes[at..at + 8]), bytes: &bytes[start..start + size],
                relocations: &bytes[relocation_start..relocation_start + relocation_bytes] });
        }
        let mut symbols: Vec<Option<Symbol>> = (0..symbol_count).map(|_| None).collect();
        let mut index = 0;
        while index < symbol_count {
            let at = symbol_start + index * 18;
            let name = if u32_at(bytes, at) == 0 { cstring(&strings[u32_at(bytes, at + 4) as usize..]) }
                else { cstring(&bytes[at..at + 8]) };
            symbols[index] = Some(Symbol { name, value: u32_at(bytes, at + 8), section: u16_at(bytes, at + 12) as i16,
                kind: u16_at(bytes, at + 14), storage: bytes[at + 16] });
            index += 1 + usize::from(bytes[at + 17]);
        }
        Self { sections, symbols }
    }
    fn section(&self, name: &str) -> &Section<'a> { self.sections.iter().find(|item| item.name == name).unwrap() }
    fn normalized_pdata(&self) -> Vec<(u32, String, u32, u16)> {
        let pdata = self.section(".pdata");
        assert_eq!((pdata.bytes.len(), pdata.relocations.len()), (24, 60));
        let mut rows = Vec::new();
        for relocation in pdata.relocations.chunks_exact(10) {
            let offset = u32_at(relocation, 0);
            let symbol = self.symbols[u32_at(relocation, 4) as usize].as_ref().unwrap();
            assert!(symbol.section > 0);
            rows.push((offset, self.sections[symbol.section as usize - 1].name.clone(),
                symbol.value.checked_add(u32_at(pdata.bytes, offset as usize)).unwrap(), u16_at(relocation, 8)));
        }
        rows.sort(); rows
    }
}

fn tool(directory: &Path, stage: &str, name: &str, arguments: &[String]) -> Vec<u8> {
    let executable = artifact::tool(name);
    let mut command = format!("tool={executable:?}\n");
    for (index, argument) in arguments.iter().enumerate() { writeln!(command, "argv[{index}]={argument:?}").unwrap(); }
    command.push_str("removed_env=CCC_OVERRIDE_OPTIONS,LINK,_LINK_\nroot_owns_overall_timeout=true\n");
    save(directory.join(format!("{stage}.command.txt")), command);
    let child = Command::new(&executable).args(arguments)
        .env_remove("CCC_OVERRIDE_OPTIONS").env_remove("LINK").env_remove("_LINK_").output();
    let result = match child {
        Ok(value) => value,
        Err(error) => {
            save(directory.join(format!("{stage}.spawn-error.txt")), error.to_string());
            panic!("root-pinned {name} failed to start: {error}");
        }
    };
    save(directory.join(format!("{stage}.stdout")), &result.stdout);
    save(directory.join(format!("{stage}.stderr")), &result.stderr);
    save(directory.join(format!("{stage}.status.txt")), format!("{}\n", result.status));
    assert!(result.status.success(), "{name}: {}", String::from_utf8_lossy(&result.stderr));
    result.stdout
}

#[test]
fn c060_one_event_object_matches_independent_assembler_without_execution() {
    let (_, plan, layout) = fixture(SOURCE);
    let encoded = native_public::encode_completion_legacy_events(&plan, &layout).unwrap();
    let own = Coff::parse(&encoded.object);
    assert_eq!(&encoded.object[4..8], &[0, 0, 0, 0]);
    assert_eq!(own.sections.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), [".text", ".pdata", ".xdata"]);
    assert_eq!(own.section(".text").bytes, encoded.bytes);
    assert!(own.section(".text").relocations.is_empty());
    let mut expected_pdata = Vec::new();
    for (ordinal, name) in ["aud_process", "aud_process_events"].into_iter().enumerate() {
        let item = function(&encoded, name);
        let at = ordinal as u32 * 12;
        expected_pdata.extend([(at, ".text".into(), item.start, 3), (at + 4, ".text".into(), item.end, 3),
                              (at + 8, ".xdata".into(), ordinal as u32 * 8, 3)]);
    }
    assert_eq!(own.normalized_pdata(), expected_pdata);
    assert_eq!(own.section(".xdata").bytes, &[1,7,2,0,7,1,19,0, 1,7,2,0,7,1,23,0]);
    let mut globals: Vec<_> = own.symbols.iter().flatten().filter(|item| item.storage == 2)
        .map(|item| item.name.as_str()).collect();
    let mut expected_globals = EXPORTS.to_vec();
    globals.sort(); expected_globals.sort(); assert_eq!(globals, expected_globals);
    for item in &encoded.functions {
        assert!(own.symbols.iter().flatten().any(|symbol| symbol.name == item.name && symbol.value == item.start
            && symbol.section == 1 && symbol.kind == 0x20 && symbol.storage == 2));
    }
    let directory = output("c060-object");
    let source = directory.join("wrapper.s");
    let original = directory.join("wrapper.obj");
    let trusted = directory.join("trusted.obj");
    save(&source, &encoded.assembly); save(&original, &encoded.object);
    save(directory.join("wrapper.bin"), &encoded.bytes);
    assert!(!trusted.exists());
    tool(&directory, "assemble", "clang", &["--target=x86_64-pc-windows-msvc".into(), "-march=x86-64".into(),
        "-mno-incremental-linker-compatible".into(), "-x".into(), "assembler".into(), "-c".into(),
        source.display().to_string(), "-o".into(), trusted.display().to_string()]);
    let assembled_bytes = fs::read(&trusted).unwrap();
    let assembled = Coff::parse(&assembled_bytes);
    assert_eq!(assembled.section(".text").bytes, encoded.bytes, "all original instruction bytes");
    assert!(assembled.section(".text").relocations.is_empty());
    assert_eq!(assembled.section(".xdata").bytes, own.section(".xdata").bytes, "all 16 unwind bytes");
    assert_eq!(assembled.normalized_pdata(), own.normalized_pdata(), "all six resolved relocation meanings");
    let listing = tool(&directory, "disassembly", "llvm-objdump", &["-d".into(), "--x86-asm-syntax=intel".into(), original.display().to_string()]);
    save(directory.join("wrapper.disassembly.txt"), &listing);
    let listing = String::from_utf8(listing).unwrap();
    assert!(!listing.lines().any(|line| line.split_whitespace().any(|word| matches!(word, "call" | "callq"))));
    assert_eq!(listing.matches("stmxcsr").count(), 2);
    assert_eq!(listing.matches("ldmxcsr").count(), 4);
    let unwind = tool(&directory, "unwind-symbols", "llvm-readobj", &["--unwind".into(), "--symbols".into(), original.display().to_string()]);
    save(directory.join("wrapper.unwind-symbols.txt"), unwind);
    save(directory.join("scope.json"), "{\"original_event_objects\":1,\"trusted_assembler_objects\":1,\"text_bytes_equal\":true,\"unwind_bytes_equal\":16,\"pdata_relocation_meanings_equal\":6,\"linked\":false,\"loaded\":false,\"machine_admission\":false,\"generated_native_executions\":0}\n");
}
