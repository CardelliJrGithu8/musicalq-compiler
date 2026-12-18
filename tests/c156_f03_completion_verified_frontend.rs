use musicalqcompiler::{module, plan::{Plan, ScalarType}, public::{Layout, Storage}, reference};
use musicalqlang::{ir::{Program, Type}, Span};
use std::{fmt::Write as _, fs::{self, File, OpenOptions}, io::{Read as _, Write as _},
    panic::{catch_unwind, resume_unwind, AssertUnwindSafe}, path::{Path, PathBuf}};

#[path = "../docs/development/C144/f03_literal_rows_01.rs"]
mod frozen;

const SOURCE: &str = include_str!("../docs/development/C144/F03-latched_01.aud");
const DESCRIPTOR: &[u8] = include_bytes!("../docs/development/C145/F03-descriptor_baseline_01.bin");
const IDENTITY: &[u8] = include_bytes!("../docs/development/C145/F03-identity_baseline_01.bin");
#[path = "support/c156_payload.rs"]
mod payload;
const REVISION: &str = "92a9a07c04f36af034839e90415157a72ad70714";
const FILE_CAP: usize = 131_072;
const METHOD_CAP: usize = 1_048_576;
const METHOD_FILES: usize = 48;
const REFERENCE_FRAME_CAP: u32 = 11;
const REFERENCE_EVENT_CAP: usize = 16;
const SCOPE: &str = "C156 current-a3fe F03 source/typed Plan/certified Legacy layout/reference and Native event emission.\n\
    Emission retains returned instruction/object/assembly data unchanged; it is not linked or loaded.\n\
    Reference zero/events are local scheduling adapters; eligibility is not host retirement.\n\
    No generated DSP, host queries, tools, linking, image or runtime admission.\n\
    Limits: 131072 bytes/file, 1048576 bytes/method, 48 files/method, four methods.\n";

#[cfg(not(target_arch = "x86_64"))]
compile_error!("C156 reference qualification requires the pinned x86_64 reference implementation");

fn ordinary_directory(path: &Path) {
    for item in path.ancestors() {
        let meta = fs::symlink_metadata(item).expect("ordinary artifact ancestor metadata");
        assert!(meta.is_dir() && !meta.file_type().is_symlink(), "ordinary artifact ancestor");
        #[cfg(windows)] {
            use std::os::windows::fs::MetadataExt;
            assert_eq!(meta.file_attributes() & 0x400, 0, "no reparse artifact ancestor");
        }
    }
}

struct Evidence { directory: PathBuf, bytes: usize, files: usize }
impl Evidence {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT")
            .expect("root must declare MUSICALQ_TEST_ARTIFACT_ROOT"));
        assert!(root.is_absolute(), "absolute root-owned artifact directory");
        ordinary_directory(&root);
        let directory = root.join(name);
        fs::create_dir(&directory).expect("fresh exclusive C156 method directory");
        let mut result = Self { directory, bytes: 0, files: 0 };
        result.save("SCOPE.txt", SCOPE.as_bytes());
        result
    }
    fn save(&mut self, leaf: &str, data: impl AsRef<[u8]>) {
        assert!(!leaf.is_empty() && leaf.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
            "single literal artifact leaf");
        let raw = data.as_ref();
        let next = self.bytes.checked_add(raw.len()).expect("bounded artifact extent");
        assert!(raw.len() <= FILE_CAP && next <= METHOD_CAP && self.files < METHOD_FILES,
            "complete evidence must fit declared limits before publication");
        let path = self.directory.join(leaf);
        let mut file = OpenOptions::new().write(true).create_new(true).open(&path)
            .expect("exclusive C156 evidence output");
        file.write_all(raw).expect("complete C156 evidence write");
        file.flush().expect("flush C156 evidence");
        file.sync_all().expect("sync C156 evidence");
        drop(file);
        let mut readback = Vec::with_capacity(raw.len() + 1);
        File::open(&path).expect("evidence readback").take((raw.len() + 1) as u64)
            .read_to_end(&mut readback).expect("bounded evidence readback");
        assert_eq!(readback.as_slice(), raw, "complete evidence physical readback");
        self.bytes = next;
        self.files += 1;
    }
}

fn retained(name: &str, body: impl FnOnce(&mut Evidence)) {
    let mut evidence = Evidence::new(name);
    let result = catch_unwind(AssertUnwindSafe(|| body(&mut evidence)));
    match result {
        Ok(()) => evidence.save("VERDICT.txt", b"C156_SOURCE_REFERENCE_EMISSION_PASS\n"),
        Err(payload) => {
            let reason = payload.downcast_ref::<String>().map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied()).unwrap_or("non-string panic");
            let message = format!("C156_SOURCE_REFERENCE_EMISSION_FAILED\n{reason}\n");
            evidence.save("VERDICT.txt", message.as_bytes());
            resume_unwind(payload);
        }
    }
}


fn retain_native(evidence: &mut Evidence, program: &Program, plan: &Plan, layout: &Layout) {
    let types = plan.value_types().unwrap();
    evidence.save("source.aud", SOURCE);
    evidence.save("public-native-events.program.json", payload::program_json(program));
    evidence.save("public-native-events.plan", plan.dump());
    evidence.save("public-native-events.plan.json", payload::plan_json(plan, &types));
    let identity = module::identity(plan).unwrap();
    let descriptor = module::descriptor(plan).unwrap();
    evidence.save("public-native-events.identity.bin", &identity);
    evidence.save("public-native-events.descriptor.bin", &descriptor);
    let layout_json = format!("{{\"storage\":\"{:?}\",\"state_bytes\":{},\"parameter_offset\":{},\"public_report_offset\":{},\"context_words\":{},\"private_report_offset\":{},\"saved_mode_offset\":{},\"mode_offset\":{},\"frame_bytes\":{},\"predicted_event_frame_bytes\":{},\"fingerprint\":{},\"completion_binding_present\":{},\"compact_present\":{},\"actual_machine_stack_admitted\":false}}\n",
        layout.storage, layout.state_bytes, layout.parameter_offset, layout.completion_offset(plan).unwrap(),
        layout.context_words(plan), layout.report_offset(plan).unwrap(), layout.saved_mode_offset(plan),
        layout.mode_offset(plan), layout.frame_bytes, musicalqcompiler::public::event_frame_bytes(plan, layout).unwrap(),
        layout.fingerprint, layout.completion_binding.is_some(), layout.compact.is_some());
    evidence.save("public-native-events.layout.json", layout_json);
    let contract = payload::source_contract(program, plan, &types);
    evidence.save("SOURCE_PLAN_OBSERVATION.json", format!("{{\"schema\":\"C156-f03-source-observation-v1\",\"language_revision\":\"{}\",\"source_program_plan_literal_graph\":{contract},\"exact_descriptor_baseline\":{},\"exact_identity_baseline\":{},\"certificate_verify\":{},\"query_words_source_model\":[1,48,52,4,3,0,1,4096,0,0,8000,192000],\"completion_info_words_source_model\":[1,16,1,0,1,0],\"event_query_words_source_model\":[1,20,12,4,4096],\"query_models_executed\":false,\"generated_dsp_executions\":0,\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false}}\n",
        musicalqcompiler::LANGUAGE_REVISION, descriptor == DESCRIPTOR, identity == IDENTITY, layout.verify_program(program, plan).is_ok()));
    let returned = musicalqcompiler::emit_native_completion_legacy_events(program);
    evidence.save("EMISSION_RESULT.txt", match &returned {
        Ok(v) => format!("Ok(PublicEncoding instruction_bytes={} object_bytes={} assembly_utf8_bytes={} functions={} stack_bytes={})\n", v.bytes.len(), v.object.len(), v.assembly.len(), v.functions.len(), v.stack_bytes),
        Err(error) => format!("Err({error:?})\n"),
    });
    let encoded = returned.expect("actual maintained Native event emitter result retained");
    evidence.save("public-native-events.bin", &encoded.bytes);
    evidence.save("public-native-events.obj", &encoded.object);
    evidence.save("public-native-events.s", &encoded.assembly);
    evidence.save("public-native-events.functions.json", payload::functions(&encoded));
    evidence.save("public-native-events.encoding.json", format!("{{\"instruction_bytes\":{},\"object_bytes\":{},\"assembly_utf8_bytes\":{},\"function_count\":{},\"stack_bytes\":{},\"bytes_format\":\"x86-64 machine instruction bytes, not bytecode\",\"returned_object_transformation\":\"none\",\"returned_assembly_transformation\":\"none\",\"decoded_no_call_proof\":false,\"machine_admission\":false,\"image_admission\":false,\"runtime_admission\":false}}\n",
        encoded.bytes.len(), encoded.object.len(), encoded.assembly.len(), encoded.functions.len(), encoded.stack_bytes));
    assert!(contract, "current source/typed Plan must retain the exact finite graph");
    assert_eq!(descriptor, DESCRIPTOR, "exact historical semantic descriptor");
    assert_eq!(identity, IDENTITY, "exact historical semantic identity");
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(plan), layout.fingerprint), (52, 24, Some(36), 0x00df_f015));
    assert_eq!((layout.context_words(plan), layout.saved_mode_offset(plan), layout.mode_offset(plan), layout.report_offset(plan), layout.frame_bytes), (26, 80, 84, Some(88), 184));
    assert!(payload::encoding_contract(&encoded), "complete contiguous returned ten-function/frame contract");
}

fn pipeline(evidence: &mut Evidence, prefix: &str, source: &str) -> (Program, Plan, Layout) {
    evidence.save(&format!("{prefix}.aud"), source.as_bytes());
    let compiled = musicalqlang::compile(source, None);
    evidence.save(&format!("{prefix}.frontend.txt"), format!("{compiled:#?}\n"));
    let program = compiled.expect("frozen source must compile; actual frontend result retained");
    let verified_program = program.verify();
    evidence.save(&format!("{prefix}.program-verify.txt"), format!("{verified_program:?}\n"));
    verified_program.expect("actual Program verification retained");
    let lowered = Plan::lower(&program);
    evidence.save(&format!("{prefix}.plan.txt"), format!("{lowered:#?}\n"));
    let plan = lowered.expect("actual Plan lowering retained");
    let verified = plan.verify();
    let types = plan.value_types();
    evidence.save(&format!("{prefix}.plan-verify.txt"), format!("verify={verified:?}\nvalue_types={types:?}\n"));
    verified.expect("actual Plan verification retained");
    let types = types.expect("actual typed Plan roots retained");
    let identity = module::identity(&plan);
    let descriptor = module::descriptor(&plan);
    evidence.save(&format!("{prefix}.descriptor-result.txt"),
        format!("identity={identity:?}\ndescriptor={descriptor:?}\n"));
    let identity = identity.expect("actual identity result retained");
    let descriptor = descriptor.expect("actual descriptor result retained");
    evidence.save(&format!("{prefix}.identity.bin"), identity);
    evidence.save(&format!("{prefix}.descriptor.bin"), descriptor);
    let admitted = Layout::new(&program, &plan);
    evidence.save(&format!("{prefix}.layout.txt"), format!("{admitted:#?}\n"));
    let layout = admitted.expect("actual Legacy public layout admission retained");
    let layout_verify = layout.verify(&plan);
    let source_verify = layout.verify_program(&program, &plan);
    let roots = plan.completion.map(|c| c.roots());
    let plan_root_types = roots.map(|values| values.map(|value| types.get(value).copied()));
    let source_root_types = program.completion.as_ref()
        .map(|c| c.roots().map(|value| program.nodes.get(value).map(|node| node.ty)));
    evidence.save(&format!("{prefix}.layout-roots.txt"), format!(
        "revision={}\nlayout_verify={layout_verify:?}\nsource_verify={source_verify:?}\n\
         state_bytes={}\nparameter_offset={}\npublic_completion_offset={:?}\n\
         fingerprint={:08x}\nstorage={:?}\ncontext_words={}\nframe_bytes={}\n\
         private_report_offset={:?}\nplan_roots={roots:?}\nplan_root_types={plan_root_types:?}\n\
         source_root_types={source_root_types:?}\nplan_completion={:?}\nsource_completion={:?}\n",
        musicalqcompiler::LANGUAGE_REVISION, layout.state_bytes, layout.parameter_offset,
        layout.completion_offset(&plan), layout.fingerprint, layout.storage, layout.context_words(&plan),
        layout.frame_bytes, layout.report_offset(&plan), plan.completion, program.completion));
    layout_verify.expect("actual layout certificate verification retained");
    source_verify.expect("actual Program/layout certificate verification retained");
    (program, plan, layout)
}

#[cfg(target_arch = "x86_64")]
fn mxcsr() -> u32 {
    let mut word = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut word, options(nostack, preserves_flags)); }
    word
}

#[cfg(target_arch = "x86_64")]
struct CallerMode(u32);
#[cfg(target_arch = "x86_64")]
impl CallerMode {
    fn enter(word: u32) -> Self {
        assert!([0x1f80, 0x1fa5, 0x7f80, 0x9fc0].contains(&word), "closed caller modes");
        let previous = mxcsr();
        unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &word, options(nostack)); }
        Self(previous)
    }
}
#[cfg(target_arch = "x86_64")]
impl Drop for CallerMode {
    fn drop(&mut self) {
        unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &self.0, options(nostack)); }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot { controls: [u32; 3], states: [u32; 2], report: [u32; 4] }
fn snapshot(evaluator: &mut reference::Evaluator) -> Snapshot {
    Snapshot {
        controls: evaluator.parameters_mut().iter().map(|value| value.to_bits()).collect::<Vec<_>>()
            .try_into().expect("exact three-parameter reference instance"),
        states: evaluator.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>()
            .try_into().expect("exact two-state reference instance"),
        report: evaluator.completion().words(),
    }
}
fn controls(evaluator: &mut reference::Evaluator, words: [u32; 3]) {
    let slots = evaluator.parameters_mut();
    assert_eq!(slots.len(), words.len(), "exact reference controls");
    for (slot, word) in slots.iter_mut().zip(words) { *slot = f32::from_bits(word); }
}

fn eligible(report: [u32; 4], token: u32, released: bool, fresh_positive: bool) -> bool {
    fresh_positive && released && token != 0 && report == [3, token, token, 0]
}

#[derive(Clone, Debug)]
struct Observation {
    frame: u32, data: Snapshot, audio: u32, lease_token: u32,
    released: bool, retire: bool, mode_before: u32, mode_after: u32,
}
fn tick(plan: &Plan, evaluator: &mut reference::Evaluator, row: &frozen::F03Row) -> Observation {
    let mode_before = mxcsr();
    let audio = evaluator.tick(plan, 0.0, 48000.0).to_bits();
    let mode_after = mxcsr();
    let data = snapshot(evaluator);
    Observation { frame: row.frame, audio, lease_token: row.lease_token, released: row.released,
        retire: eligible(data.report, row.lease_token, row.released, true), data, mode_before, mode_after }
}
fn timeline(plan: &Plan, rows: &[frozen::F03Row], evidence: &mut Evidence,
    leaf: &str) -> (reference::Evaluator, Vec<Observation>) {
    assert!(rows.len() <= REFERENCE_FRAME_CAP as usize, "bounded reference timeline");
    let mut evaluator = reference::Evaluator::new(plan);
    let mut observations = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| {
        for row in rows {
            controls(&mut evaluator, row.controls);
            observations.push(tick(plan, &mut evaluator, row));
        }
    }));
    evidence.save(leaf, csv(&observations));
    if let Err(payload) = result { resume_unwind(payload); }
    (evaluator, observations)
}
fn csv(rows: &[Observation]) -> String {
    let mut text = String::from("frame,on_control,off_control,confirm,audio,seen_on,seen_off,flags,on_report,off_report,reserved,lease_token,released,eligible,mxcsr_before,mxcsr_after\n");
    for row in rows {
        writeln!(text, "{},{:08x},{:08x},{:08x},{:08x},{:08x},{:08x},{:08x},{:08x},{:08x},{:08x},{:08x},{},{},{:08x},{:08x}",
            row.frame, row.data.controls[0], row.data.controls[1], row.data.controls[2], row.audio,
            row.data.states[0], row.data.states[1], row.data.report[0], row.data.report[1],
            row.data.report[2], row.data.report[3], row.lease_token, u8::from(row.released),
            u8::from(row.retire), row.mode_before, row.mode_after).unwrap();
    }
    text
}
fn compare_rows(actual: &[Observation], literal: &[frozen::F03Row]) {
    assert_eq!(actual.len(), literal.len());
    for (got, want) in actual.iter().zip(literal) {
        assert_eq!(got.frame, want.frame);
        assert_eq!(got.data.controls, want.controls, "controls at frame {}", want.frame);
        assert_eq!(got.audio, want.audio, "audio at frame {}", want.frame);
        assert_eq!(got.data.states, want.states, "states at frame {}", want.frame);
        assert_eq!(got.data.report, want.report, "report at frame {}", want.frame);
        assert_eq!((got.lease_token, got.released, got.retire), (want.lease_token, want.released, want.retire),
            "local eligibility at frame {}", want.frame);
        assert_eq!(got.mode_after, got.mode_before, "caller MXCSR restored at frame {}", want.frame);
    }
}

#[derive(Debug)]
struct Applied { ordinal: usize, frame: u32, parameter: u32, word: u32, before: [u32; 3], after: [u32; 3] }
fn ordered_adapter(plan: &Plan, evaluator: &mut reference::Evaluator, frames: u32,
    events: &[(u32, u32, u32)], literal: &[frozen::F03Row]) -> Result<(Vec<Observation>, Vec<Applied>), String> {
    if frames > REFERENCE_FRAME_CAP || events.len() > REFERENCE_EVENT_CAP || literal.len() != frames as usize {
        return Err("bounded test-adapter frame/event extent".into());
    }
    let mut previous = 0;
    for &(frame, parameter, _) in events {
        if frame >= frames || frame < previous || parameter >= 3 { return Err("test-adapter event preflight".into()); }
        previous = frame;
    }
    let mut observations = Vec::new();
    let mut applied = Vec::new();
    let mut cursor = 0;
    for frame in 0..frames {
        while cursor < events.len() && events[cursor].0 == frame {
            let (_, parameter, word) = events[cursor];
            let before = snapshot(evaluator).controls;
            evaluator.parameters_mut()[parameter as usize] = f32::from_bits(word);
            let after = snapshot(evaluator).controls;
            applied.push(Applied { ordinal: cursor, frame, parameter, word, before, after });
            cursor += 1;
        }
        observations.push(tick(plan, evaluator, &literal[frame as usize]));
    }
    Ok((observations, applied))
}

#[test]
fn c156_f03_current_source_emits_and_matches_all_eleven_literal_rows() {
    retained("c156-f03-literals", |evidence| {
        let (program, plan, layout) = pipeline(evidence, "f03", SOURCE);
        retain_native(evidence, &program, &plan, &layout);
        let mut initial = reference::Evaluator::new(&plan);
        let observed_initial = snapshot(&mut initial);
        evidence.save("initial.txt", format!("{observed_initial:?}\n"));
        let (_, actual) = timeline(&plan, &frozen::F03_ROWS, evidence, "observed-frames.csv");
        assert_eq!(musicalqcompiler::LANGUAGE_REVISION, REVISION);
        assert_eq!(SOURCE.len(), 634);
        assert_eq!(musicalqlang::table_resource::sha256(SOURCE.as_bytes()), "3a1c6ad74a80588810a73864745d1c2cd46901f5c60272af92c2ba1583c1ecb8");
        assert_eq!(program.states.len(), 2); assert_eq!(program.params.len(), 3);
        assert_eq!(plan.state_initial, frozen::F03_INITIAL_STATES);
        assert_eq!(plan.parameter_initial, frozen::F03_INITIAL_CONTROLS);
        assert_eq!(plan.persistent_types().unwrap(), [ScalarType::F32; 2]);
        assert_eq!(observed_initial, Snapshot { controls: frozen::F03_INITIAL_CONTROLS,
            states: frozen::F03_INITIAL_STATES, report: frozen::F03_INITIAL_REPORT });
        assert_eq!(layout.storage, Storage::Legacy); assert!(layout.completion_binding.is_some());
        assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (52, 24, Some(36)));
        assert_eq!(layout.fingerprint >> 20, 13);
        let c = plan.completion.expect("F03 observation retained");
        assert_eq!((c.on_parameter, c.off_parameter), (0, 1));
        assert_eq!(plan.writes, [(0, c.on_token), (1, c.off_token)]);
        let types = plan.value_types().unwrap();
        assert_eq!(c.roots().map(|root| types[root]), [ScalarType::Bool, ScalarType::F32, ScalarType::F32]);
        let roots = program.completion.as_ref().unwrap().roots();
        assert_eq!(roots.map(|root| program.nodes[root].ty), [Type::Bool, Type::F32, Type::F32]);
        assert_eq!((0..3).map(|index| program.param_info.get(&index).and_then(|info| info.id)).collect::<Vec<_>>(),
            vec![Some(900), Some(901), Some(902)]);
        compare_rows(&actual, &frozen::F03_ROWS);
        assert_eq!(actual.iter().filter(|row| row.retire).map(|row| row.frame).collect::<Vec<_>>(), [2, 6, 8, 10]);
        assert_eq!(actual[7].data.report, [3, 0x40000000, 0x40000000, 0]);
        assert!(!actual[7].retire, "old matched tokens cannot complete a new lease token");
    });
}

#[test]
fn c156_f03_reference_adapter_zero_duplicate_and_causal_controls() {
    retained("c156-f03-causal", |evidence| {
        let (_, plan, _) = pipeline(evidence, "f03", SOURCE);
        let mut zero_records = Vec::new();
        let mut zero_prefix_ticks = Vec::new();
        for case in &frozen::F03_ZERO_CASES {
            let mut evaluator = reference::Evaluator::new(&plan);
            if let Some(last) = case.after_frame {
                let (completed, prefix) = timeline(&plan, &frozen::F03_ROWS[..=last as usize],
                    evidence, "zero-prefix-frames.csv");
                evaluator = completed;
                zero_prefix_ticks.extend(prefix);
            }
            let before = snapshot(&mut evaluator);
            let zero = ordered_adapter(&plan, &mut evaluator, 0, &[], &[]);
            let after = snapshot(&mut evaluator);
            let repeated_read = evaluator.completion().words();
            let retire = eligible(after.report, case.lease_token, case.released, false);
            zero_records.push((case.name, before, after, repeated_read, retire, zero));
        }
        evidence.save("zero-adapter.txt", format!("{zero_records:#?}\n"));
        let initial_positive_literal = frozen::F03Row { frame: 0,
            controls: frozen::F03_INITIAL_CONTROLS, audio: 0, states: frozen::F03_INITIAL_STATES,
            report: [1, 0, 0, 0], lease_token: 0, released: false, retire: false };
        let mut initial_positive_evaluator = reference::Evaluator::new(&plan);
        let initial_positive = tick(&plan, &mut initial_positive_evaluator, &initial_positive_literal);
        evidence.save("initial-one-positive-tick.csv", csv(std::slice::from_ref(&initial_positive)));
        let mut evaluator = reference::Evaluator::new(&plan);
        let (ordered, applied) = ordered_adapter(&plan, &mut evaluator, 3,
            &frozen::F03_ORDERED_EVENTS, &frozen::F03_ORDERED_ROWS).expect("frozen local event schedule");
        evidence.save("ordered-frames.csv", csv(&ordered));
        evidence.save("ordered-parameter-writes.txt", format!("{applied:#?}\n"));
        let mut reversed_events = frozen::F03_ORDERED_EVENTS;
        reversed_events.swap(0, 1);
        let mut alternate = reference::Evaluator::new(&plan);
        let (reversed, reversed_applied) = ordered_adapter(&plan, &mut alternate, 3,
            &reversed_events, &frozen::F03_ORDERED_ROWS).expect("valid duplicate-order causal schedule");
        evidence.save("reversed-duplicate-frames.csv", csv(&reversed));
        evidence.save("reversed-duplicate-writes.txt", format!("{reversed_applied:#?}\n"));
        let mut confirm_rows = frozen::F03_ROWS[..2].to_vec();
        confirm_rows[1].controls[2] = 0x3f800000;
        let (_, confirmed) = timeline(&plan, &confirm_rows, evidence, "confirm-zero-to-one.csv");
        let mut off_rows = frozen::F03_ROWS[..4].to_vec();
        off_rows[3].controls[1] = 0x40000000;
        let (_, matched_off) = timeline(&plan, &off_rows, evidence, "off-mismatch-to-match.csv");
        let mut refused = reference::Evaluator::new(&plan);
        let before_refusal = snapshot(&mut refused);
        let invalid = [(0, 0, 0x3f800000), (1, 1, 0x3f800000), (2, 3, 0x3f800000)];
        let refusal = ordered_adapter(&plan, &mut refused, 3, &invalid, &frozen::F03_ORDERED_ROWS);
        let after_refusal = snapshot(&mut refused);
        evidence.save("adapter-refusal.txt", format!("before={before_refusal:?}\nafter={after_refusal:?}\nresult={refusal:?}\n"));
        for ((name, before, after, read, retire, zero), literal) in zero_records.iter().zip(&frozen::F03_ZERO_CASES) {
            assert_eq!(*name, literal.name); assert_eq!(before, after);
            assert_eq!(after, &Snapshot { controls: literal.controls, states: literal.states, report: literal.report });
            assert_eq!(*read, literal.report); assert_eq!(*retire, literal.retire);
            assert!(zero.as_ref().is_ok_and(|(ticks, writes)| ticks.is_empty() && writes.is_empty()));
        }
        compare_rows(&zero_prefix_ticks, &frozen::F03_ROWS[..8]);
        compare_rows(std::slice::from_ref(&initial_positive), std::slice::from_ref(&initial_positive_literal));
        assert_eq!(initial_positive.data.states, frozen::F03_INITIAL_STATES);
        assert_eq!(initial_positive.data.report, [1, 0, 0, 0]);
        assert_ne!(initial_positive.data.report, zero_records[0].2.report,
            "one actual positive tick publishes VALID while the no-tick initial adapter does not");
        compare_rows(&ordered, &frozen::F03_ORDERED_ROWS);
        assert_eq!(applied.len(), frozen::F03_ORDERED_EVENTS.len());
        for (write, &(frame, parameter, word)) in applied.iter().zip(&frozen::F03_ORDERED_EVENTS) {
            assert_eq!((write.frame, write.parameter, write.word), (frame, parameter, word));
            assert_eq!(write.after[parameter as usize], word);
            for index in 0..3 { if index != parameter as usize { assert_eq!(write.before[index], write.after[index]); } }
        }
        assert_eq!(applied.iter().map(|write| write.ordinal).collect::<Vec<_>>(), (0..11).collect::<Vec<_>>());
        assert_eq!(reversed[0].data.report, [3, 0x3f800000, 0x3f800000, 0]);
        assert_ne!(reversed[0].data.report, ordered[0].data.report, "duplicate order changes actual source meaning");
        assert_eq!(confirmed[1].data.report, [3, 0x3f800000, 0x3f800000, 0]);
        assert_ne!(confirmed[1].data.report, frozen::F03_ROWS[1].report, "confirm=0 is a real freeze discriminator");
        assert_eq!(matched_off[3].data.report, [3, 0x40000000, 0x40000000, 0]);
        assert_ne!(matched_off[3].data.report, frozen::F03_ROWS[3].report, "mismatched off token prevents completion");
        assert!(refusal.is_err()); assert_eq!(before_refusal, after_refusal, "local preflight precedes every setter/tick");
    });
}

#[test]
fn c156_f03_current_certificates_bind_exact_meaning_and_policy() {
    retained("c156-f03-certificates", |evidence| {
        let (program, plan, layout) = pipeline(evidence, "f03", SOURCE);
        let clone_verify = layout.clone().verify_program(&program.clone(), &plan.clone());
        let mut diagnostic_only = plan.clone();
        for value in &mut diagnostic_only.values { value.span = Span { start: 7, end: 19 }; }
        let diagnostic_verify = layout.verify_program(&program, &diagnostic_only);
        let diagnostic_descriptor = module::descriptor(&diagnostic_only);
        evidence.save("diagnostic-span-descriptor.txt", format!("{diagnostic_descriptor:?}\n"));
        let mut checks: Vec<(&str, Result<(), String>)> = Vec::new();
        let mut absent = layout.clone(); absent.completion_binding = None;
        checks.push(("missing-certificate", absent.verify(&plan)));
        let mut policy = layout.clone(); policy.storage = Storage::Ssa;
        checks.push(("changed-storage-policy", policy.verify(&plan)));
        let mut initial = plan.clone(); initial.state_initial[0] = 0x3f800000;
        checks.push(("changed-initial-state", layout.verify(&initial)));
        checks.push(("source-plan-initial-mismatch", Layout::new(&program, &initial).map(|_| ())));
        let mut same_control = plan.clone();
        let on_parameter = same_control.completion.unwrap().on_parameter;
        same_control.completion.as_mut().unwrap().off_parameter = on_parameter;
        checks.push(("repeated-completion-control", layout.verify(&same_control)));
        evidence.save("certificate-prefix.txt", format!(
            "clone={clone_verify:?}\nspan_only={diagnostic_verify:?}\nrefusals={checks:#?}\n"));
        let mut shared_source = program.clone();
        shared_source.completion.as_mut().unwrap().off_token = program.completion.as_ref().unwrap().on_token;
        let shared = Plan::lower(&shared_source);
        evidence.save("shared-token-plan.txt", format!("{shared:#?}\n"));
        let shared = shared.expect("legal shared-root contrast");
        let shared_layout = Layout::new(&shared_source, &shared);
        evidence.save("shared-token-layout.txt", format!("{shared_layout:#?}\n"));
        let shared_layout = shared_layout.expect("new exact certificate for changed meaning");
        let mut substituted = layout.clone(); substituted.completion_binding = shared_layout.completion_binding.clone();
        checks.push(("substituted-meaning-certificate", substituted.verify(&plan)));
        checks.push(("stale-certificate-changed-root", layout.verify(&shared)));
        checks.push(("source-plan-root-mismatch", Layout::new(&program, &shared).map(|_| ())));
        let mut ranged = program.clone(); ranged.param_info.entry(0).or_default().range = Some((0.0, 1.0));
        checks.push(("ranged-on-control", layout.verify_program(&ranged, &plan)));
        let mut stepped = program.clone(); stepped.param_info.entry(1).or_default().steps = Some(2);
        checks.push(("stepped-off-control", layout.verify_program(&stepped, &plan)));
        let shared_descriptor = module::descriptor(&shared);
        evidence.save("shared-token-descriptor.txt", format!("{shared_descriptor:?}\n"));
        evidence.save("certificate-results.txt", format!("clone={clone_verify:?}\nspan_only={diagnostic_verify:?}\nrefusals={checks:#?}\n"));
        clone_verify.unwrap(); diagnostic_verify.unwrap();
        assert_eq!(diagnostic_descriptor.unwrap(), module::descriptor(&plan).unwrap());
        assert_ne!(shared_descriptor.unwrap(), module::descriptor(&plan).unwrap());
        shared_layout.verify_program(&shared_source, &shared).unwrap();
        assert_eq!(shared_layout.fingerprint, layout.fingerprint, "public layout tags alone do not certify meaning");
        for (label, result) in checks { assert!(result.is_err(), "stale or ineligible certificate accepted: {label}"); }
    });
}

#[test]
fn c156_f03_reference_mode_guard_restores_all_declared_caller_modes() {
    retained("c156-f03-mode", |evidence| {
        let (_, plan, _) = pipeline(evidence, "f03", SOURCE);
        let mut modes = Vec::new();
        let mut observations = Vec::new();
        for caller in [0x1f80, 0x1fa5, 0x7f80, 0x9fc0] {
            let incoming = mxcsr();
            let guard = CallerMode::enter(caller);
            let before = mxcsr();
            let inner_guard = reference::ModeGuard::enter();
            let inner = mxcsr();
            drop(inner_guard);
            let restored_guard = mxcsr();
            let mut evaluator = reference::Evaluator::new(&plan);
            controls(&mut evaluator, frozen::F03_ROWS[0].controls);
            let observed = tick(&plan, &mut evaluator, &frozen::F03_ROWS[0]);
            let restored_tick = mxcsr();
            drop(guard);
            let outgoing = mxcsr();
            modes.push((caller, incoming, before, inner, restored_guard, restored_tick, outgoing));
            observations.push(observed);
        }
        evidence.save("caller-mode-observations.txt", format!("{modes:#?}\n"));
        evidence.save("reference-frames.csv", csv(&observations));
        for &(caller, incoming, before, inner, restored_guard, restored_tick, outgoing) in &modes {
            assert_eq!(before, caller); assert_eq!(inner, musicalqcompiler::plan::FP_MODE);
            assert_eq!(restored_guard, caller); assert_eq!(restored_tick, caller); assert_eq!(outgoing, incoming);
        }
        for observed in observations { compare_rows(&[observed], &frozen::F03_ROWS[..1]); }
    });
}
