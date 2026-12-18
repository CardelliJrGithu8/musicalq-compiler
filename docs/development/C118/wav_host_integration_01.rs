use musicalqcompiler::{host::{ExecutionMode, Instance}, module,
    plan::{Plan, ScalarType, FP_MODE}, reference::Evaluator, wav};
use std::{fmt::Write, fs::{self, File, OpenOptions}, io::{Read, Write as IoWrite},
    path::Path, process::ExitCode};

const ROOT: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler";
const OUTPUT: &str = r"C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler\artifacts\C118-wav-integration-01\run-01";
const FIXTURE_PATH: &str = "docs/development/C117/fixtures/native_fixed_delay_expression.aud";
const PLAN_PATH: &str = "artifacts/checkpoint-C117-01/native-01/native.plan";
const DESCRIPTOR_PATH: &str = "artifacts/checkpoint-C117-01/native-01/native.descriptor.bin";
const IMAGE_PATH: &str = "artifacts/checkpoint-C117-01/native-01/native.dll";
const SOURCE: &str = include_str!("../C117/fixtures/native_fixed_delay_expression.aud");
const RETAINED_PLAN: &str = include_str!("../../../artifacts/checkpoint-C117-01/native-01/native.plan");
const RETAINED_DESCRIPTOR: &[u8] = include_bytes!("../../../artifacts/checkpoint-C117-01/native-01/native.descriptor.bin");
const RETAINED_IMAGE: &[u8] = include_bytes!("../../../artifacts/checkpoint-C117-01/native-01/native.dll");
const INITIAL: [u32; 10] = [0x3e80_0000, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const FIRST_EIGHT: [u32; 8] = [0, 0x3e80_0400, 0xb800_0000, 0x3800_0000,
    0xb800_0000, 0x3800_0000, 0xb800_0000, 0x3800_0000];
const FRAMES: usize = 8205;
const PARTITIONS: [usize; 3] = [4096, 4096, 13];
const REPORT_CAP: usize = 2 * 1024 * 1024 - 8192;
const STDOUT_CAP: usize = 4096;
const CANARY: u32 = 0x7fc1_2345;

fn need(value: bool, reason: &str) -> Result<(), String> {
    if value { Ok(()) } else { Err(reason.to_owned()) }
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => write!(out, "\\u{:04x}", c as u32).unwrap(), c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn words(values: &[u32]) -> String {
    format!("[{}]", values.iter().map(|value| format!("\"0x{value:08x}\"")).collect::<Vec<_>>().join(","))
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }
fn mode_name(mode: ExecutionMode) -> &'static str {
    match mode { ExecutionMode::Block => "Block", ExecutionMode::Tick => "Tick" }
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

struct CallerMode(u32);
impl CallerMode {
    fn install(value: u32) -> Self {
        let previous = mxcsr();
        unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack)); }
        Self(previous)
    }
}
impl Drop for CallerMode {
    fn drop(&mut self) { unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &self.0, options(nostack)); } }
}

fn add(mut a: f32, b: f32) -> f32 {
    unsafe { std::arch::asm!("addss {a}, {b}", a = inout(xmm_reg) a, b = in(xmm_reg) b, options(nostack)); }
    a
}

fn mul(mut a: f32, b: f32) -> f32 {
    unsafe { std::arch::asm!("mulss {a}, {b}", a = inout(xmm_reg) a, b = in(xmm_reg) b, options(nostack)); }
    a
}

struct Queue { state: [u32; 10] }
impl Queue {
    fn tick(&mut self, input: u32) -> u32 {
        let _guard = CallerMode::install(FP_MODE);
        let old = self.state;
        let output = add(add(f32::from_bits(old[1]), f32::from_bits(old[2])), f32::from_bits(old[9]));
        let next = add(f32::from_bits(old[0]), mul(f32::from_bits(old[9]), 0.5));
        self.state[0] = input; self.state[1] = input; self.state[2] = next.to_bits();
        self.state[3..10].copy_from_slice(&old[2..9]);
        output.to_bits()
    }
}

fn input_integer(index: usize) -> i16 {
    let magnitude = (index + 1) as i16;
    if index & 1 == 0 { magnitude } else { -magnitude }
}

fn input_word(index: usize) -> u32 {
    let magnitude = (index + 1) as u32;
    let top = 31 - magnitude.leading_zeros();
    let sign = if index & 1 == 0 { 0 } else { 0x8000_0000 };
    sign | ((top + 112) << 23) | ((magnitude << (23 - top)) & 0x007f_ffff)
}

fn wav_bytes(format: u16, payload: &[u8]) -> Vec<u8> {
    let width = if format == 1 { 2u16 } else { 4u16 };
    let mut out = Vec::with_capacity(44 + payload.len());
    out.extend_from_slice(b"RIFF"); out.extend_from_slice(&(36 + payload.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt "); out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&format.to_le_bytes()); out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&48000u32.to_le_bytes()); out.extend_from_slice(&(48000 * u32::from(width)).to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes()); out.extend_from_slice(&(width * 8).to_le_bytes());
    out.extend_from_slice(b"data"); out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

fn write_new(path: &Path, data: &[u8], cap: usize) -> Result<(), String> {
    need(data.len() <= cap, "bounded exclusive publication")?;
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
    file.write_all(data).map_err(|e| e.to_string())?;
    file.flush().map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    need(fs::read(path).map_err(|e| e.to_string())? == data, "exclusive publication readback")
}

fn protected_equal(path: &Path, expected: &[u8]) -> Result<File, String> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut file = OpenOptions::new().read(true).share_mode(1).open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    need(meta.is_file() && meta.len() == expected.len() as u64, "held input regular file and exact extent")?;
    let mut actual = Vec::new();
    (&mut file).take(expected.len() as u64 + 1).read_to_end(&mut actual).map_err(|e| e.to_string())?;
    need(actual == expected, "whole held input byte identity")?;
    Ok(file)
}

fn bind_inputs() -> Result<Vec<File>, String> {
    [(FIXTURE_PATH, SOURCE.as_bytes()), (PLAN_PATH, RETAINED_PLAN.as_bytes()),
        (DESCRIPTOR_PATH, RETAINED_DESCRIPTOR), (IMAGE_PATH, RETAINED_IMAGE)]
        .iter().map(|(path, expected)| protected_equal(&Path::new(ROOT).join(path), expected)).collect()
}

#[derive(Default)]
struct Evidence {
    stage: &'static str, owned: bool, error: Option<String>, initial_mxcsr: u32, final_mxcsr: u32,
    bind_sets: usize, compiles: usize, lowers: usize, dumps: usize, descriptors: usize,
    queue_steps: usize, reference_steps: usize, loads: usize, load_successes: usize,
    attempts: usize, returns: usize, successes: usize, frames: usize, read_calls: usize,
    slice_decodes: usize, writes: usize, roundtrips: usize, inputs: Vec<u32>, expected: Vec<u32>,
    reference: Vec<u32>, model_failure: Option<String>, model_boundaries: Vec<String>, input_records: Vec<String>,
    load_records: Vec<String>, callbacks: Vec<String>, output_records: Vec<String>,
}

impl Evidence {
    fn json(&self, passed: bool) -> String {
        format!(concat!("{{\"schema\":\"C118-wav-host-integration-report-v1\",\"passed\":{},\"stage\":{},\"error\":{},",
            "\"claim\":\"shared WAV parser, host and writer integration; actual audioc CLI end-to-end not verified\",",
            "\"source_build_input_hash_authentication_required_in_external_admission\":true,\"artifact_comparison\":\"whole frozen bytes before every host load\",",
            "\"initial_mxcsr\":{},\"final_mxcsr\":{},\"input_words\":{},\"queue_output_words\":{},\"reference_output_words\":{},",
            "\"model_failure\":{},\"model_boundaries\":[{}],\"input_records\":[{}],\"load_records\":[{}],\"callbacks\":[{}],\"output_records\":[{}],",
            "\"counts\":{{\"artifact_binding_sets\":{},\"frontend_compiles\":{},\"plan_lowers\":{},\"plan_dumps\":{},\"explicit_descriptors\":{},",
            "\"queue_steps\":{},\"reference_steps\":{},\"host_load_attempts\":{},\"host_load_successes\":{},\"callback_attempts\":{},",
            "\"callback_returns\":{},\"callback_successes\":{},\"processed_frames\":{},\"input_file_reads\":{},\"explicit_slice_decodes\":{},",
            "\"host_wav_writes\":{},\"output_roundtrips\":{},\"artifact_build_calls\":0,\"new_dsp_codegen_calls\":0,\"cli_processes\":0}}}}"),
            passed,quoted(self.stage),self.error.as_ref().map_or("null".into(),|e|quoted(e)),
            self.initial_mxcsr,self.final_mxcsr,words(&self.inputs),words(&self.expected),words(&self.reference),
            self.model_failure.as_deref().unwrap_or("null"),self.model_boundaries.join(","),self.input_records.join(","),self.load_records.join(","),self.callbacks.join(","),self.output_records.join(","),
            self.bind_sets,self.compiles,self.lowers,self.dumps,self.descriptors,self.queue_steps,self.reference_steps,self.loads,
            self.load_successes,self.attempts,self.returns,self.successes,self.frames,self.read_calls,self.slice_decodes,self.writes,self.roundtrips)
    }
}

fn run(e: &mut Evidence) -> Result<(), String> {
    e.stage = "held-inputs";
    let _held = bind_inputs()?; e.bind_sets += 1;
    need(SOURCE.len() == 482 && RETAINED_PLAN.len() == 1159 && RETAINED_DESCRIPTOR.len() == 736
        && RETAINED_IMAGE.len() == 3584, "frozen C117 input extents")?;
    e.stage = "semantic-plan";
    e.compiles += 1;
    let program = musicalqlang::compile(SOURCE, Some("FixedDelay")).map_err(|value| value.diagnostic("fixture", SOURCE))?;
    e.lowers += 1; let plan = Plan::lower(&program)?;
    e.dumps += 1; let dump = plan.dump();
    e.descriptors += 1; let descriptor = module::descriptor(&plan)?;
    need(dump == RETAINED_PLAN && descriptor == RETAINED_DESCRIPTOR, "whole retained Plan and descriptor")?;
    need(FP_MODE == 0x9fc0 && plan.state_initial == INITIAL && plan.state_types == vec![ScalarType::F32; 10]
        && plan.parameter_initial == [0x3f00_0000] && plan.context_words() == 42 && plan.has_input
        && plan.completion.is_none() && plan.tables.is_empty(), "frozen semantic layout")?;
    e.inputs = (0..FRAMES).map(input_word).collect();
    need(e.inputs.iter().copied().collect::<std::collections::BTreeSet<_>>().len() == FRAMES
        && e.inputs.iter().all(|word| word & 0x7fff_ffff != 0), "distinct nonzero input words")?;
    e.stage = "independent-model";
    let mut queue = Queue { state: INITIAL };
    let mut evaluator = Evaluator::new(&plan);
    need(bits(evaluator.state()) == INITIAL && evaluator.parameters_mut()[0].to_bits() == 0x3f00_0000, "model initial identity")?;
    let mut boundaries = Vec::new();
    for index in 0..FRAMES {
        e.queue_steps += 1; let expected = queue.tick(e.inputs[index]);
        e.reference_steps += 1; let reference = evaluator.tick(&plan, f32::from_bits(e.inputs[index]), 48000.0).to_bits();
        e.expected.push(expected); e.reference.push(reference);
        let state = bits(evaluator.state());
        let gain = evaluator.parameters_mut()[0].to_bits();
        let matched = expected == reference && state == queue.state && gain == 0x3f00_0000;
        if !matched {
            e.model_failure = Some(format!("{{\"frame\":{},\"input_word\":{},\"queue_output\":{},\"reference_output\":{},\"queue_state_words\":{},\"reference_state_words\":{},\"reference_gain\":{}}}",
                index,words(&[e.inputs[index]]),words(&[expected]),words(&[reference]),words(&queue.state),words(&state),words(&[gain])));
        }
        need(matched, "queue and Evaluator every-frame raw output/state/parameter identity")?;
        if [4096, 8192, FRAMES].contains(&(index + 1)) {
            boundaries.push(queue.state);
            e.model_boundaries.push(format!("{{\"end_frame\":{},\"queue_state_words\":{},\"reference_state_words\":{},\"parameter_word\":\"0x3f000000\"}}",
                index + 1,words(&queue.state),words(&state)));
        }
    }
    need(e.expected[..8] == FIRST_EIGHT, "manual first-eight oracle sanity")?;
    e.stage = "own-output-directory";
    fs::create_dir(OUTPUT).map_err(|e| e.to_string())?; e.owned = true;
    for format in [1u16, 3u16] {
        let name = if format == 1 { "pcm16" } else { "float32" };
        e.stage = "input-wav";
        let payload: Vec<u8> = if format == 1 { (0..FRAMES).flat_map(|index| input_integer(index).to_le_bytes()).collect() }
            else { e.inputs.iter().flat_map(|word| word.to_le_bytes()).collect() };
        let encoded = wav_bytes(format, &payload);
        let input_path = Path::new(OUTPUT).join(format!("input-{name}.wav"));
        write_new(&input_path, &encoded, 44 + FRAMES * 4)?;
        let _input_handle = protected_equal(&input_path, &encoded)?;
        e.read_calls += 1;
        let decoded = wav::read_mono_48k(&input_path)?;
        let decoded_words = bits(&decoded);
        e.input_records.push(format!("{{\"format\":{},\"path\":{},\"bytes\":{},\"decoded_words\":{}}}",
            quoted(name),quoted(&input_path.to_string_lossy()),encoded.len(),words(&decoded_words)));
        need(decoded_words == e.inputs && decoded.len() == FRAMES, "all decoded input words")?;
        for mode in [ExecutionMode::Block, ExecutionMode::Tick] {
            e.stage = "host-load";
            let _checked = bind_inputs()?; e.bind_sets += 1;
            let caller = if mode == ExecutionMode::Block { 0x9fe5 } else { 0x1f80 };
            e.loads += 1;
            let guard = CallerMode::install(caller);
            let before = mxcsr();
            let loaded = unsafe { Instance::load_prepared(&Path::new(ROOT).join(IMAGE_PATH), &plan, 48000.0, 4096) };
            let after = mxcsr(); drop(guard);
            e.load_records.push(format!("{{\"format\":{},\"mode\":{},\"caller_before\":{},\"caller_after\":{},\"loader_mxcsr_preservation_claimed\":false,\"error\":{}}}",
                quoted(name),quoted(mode_name(mode)),before,after,loaded.as_ref().err().map_or("null".into(),|v|quoted(v))));
            let mut instance = loaded?; e.load_successes += 1;
            instance.set_execution_mode(mode);
            need(instance.state() == INITIAL && bits(instance.parameters()) == [0x3f00_0000]
                && instance.max_frames() == 4096 && instance.sample_rate().to_bits() == 48000.0f32.to_bits()
                && instance.execution_mode() == mode, "loaded host snapshot")?;
            let mut output = vec![f32::from_bits(CANARY); FRAMES];
            let mut start = 0;
            for (index, frames) in PARTITIONS.iter().copied().enumerate() {
                e.stage = "host-process";
                let end = start + frames;
                let old_state = instance.state().to_vec();
                let guard = CallerMode::install(caller);
                let before = mxcsr(); e.attempts += 1;
                let result = instance.process(&decoded[start..end], &mut output[start..end]);
                let after = mxcsr(); drop(guard); e.returns += 1;
                let actual = bits(&output[start..end]);
                let state = instance.state().to_vec();
                e.callbacks.push(format!(concat!("{{\"format\":{},\"mode\":{},\"start\":{},\"frames\":{},\"caller_before\":{},\"caller_after\":{},",
                    "\"before_state_words\":{},\"after_state_words\":{},\"parameter_words\":{},\"sample_rate_word\":{},\"max_frames\":{},\"observed_mode\":{},\"output_words\":{},\"error\":{}}}"),
                    quoted(name),quoted(mode_name(mode)),start,frames,before,after,words(&old_state),words(&state),
                    words(&bits(instance.parameters())),instance.sample_rate().to_bits(),instance.max_frames(),quoted(mode_name(instance.execution_mode())),
                    words(&actual),result.as_ref().err().map_or("null".into(),|v|quoted(&v.to_string()))));
                result.map_err(|value| value.to_string())?; e.successes += 1; e.frames += frames;
                need(before == caller && after == caller, "host callback exact MXCSR preservation")?;
                need(actual == e.expected[start..end] && state == boundaries[index]
                    && bits(instance.parameters()) == [0x3f00_0000] && instance.max_frames() == 4096
                    && instance.sample_rate().to_bits() == 48000.0f32.to_bits() && instance.execution_mode() == mode,
                    "every host output and boundary snapshot raw identity")?;
                start = end;
            }
            need(start == FRAMES && bits(&decoded) == e.inputs && fs::read(&input_path).map_err(|e|e.to_string())? == encoded,
                "full clip consumed once and input bytes/words preserved")?;
            e.stage = "output-wav";
            let output_path = Path::new(OUTPUT).join(format!("output-{name}-{}.wav", mode_name(mode)));
            need(!output_path.try_exists().map_err(|e|e.to_string())?, "fresh output WAV path")?;
            e.writes += 1; musicalqcompiler::host::write_wav(&output_path, &output, 48000)?;
            let actual = fs::read(&output_path).map_err(|e|e.to_string())?;
            let payload: Vec<u8> = e.expected.iter().flat_map(|word|word.to_le_bytes()).collect();
            let expected_wav = wav_bytes(3, &payload);
            e.slice_decodes += 1; let roundtrip = wav::decode_mono_48k(&actual)?;
            e.output_records.push(format!("{{\"format\":{},\"mode\":{},\"path\":{},\"bytes\":{},\"roundtrip_words\":{}}}",
                quoted(name),quoted(mode_name(mode)),quoted(&output_path.to_string_lossy()),actual.len(),words(&bits(&roundtrip))));
            need(actual == expected_wav && bits(&roundtrip) == e.expected, "independent complete output WAV bytes and roundtrip")?;
            e.roundtrips += 1;
        }
    }
    e.stage = "final-inputs";
    let _checked = bind_inputs()?; e.bind_sets += 1;
    let mut names = Vec::new();
    for entry in fs::read_dir(OUTPUT).map_err(|e|e.to_string())? {
        let entry = entry.map_err(|e|e.to_string())?;
        need(entry.file_type().map_err(|e|e.to_string())?.is_file(), "ordinary flat owned output namespace")?;
        names.push(entry.file_name().into_string().map_err(|_|"output filename encoding")?);
    }
    names.sort();
    need(names == ["input-float32.wav", "input-pcm16.wav", "output-float32-Block.wav", "output-float32-Tick.wav",
        "output-pcm16-Block.wav", "output-pcm16-Tick.wav"], "complete six-file pre-report namespace")?;
    need((e.bind_sets,e.compiles,e.lowers,e.dumps,e.descriptors,e.queue_steps,e.reference_steps) == (6,1,1,1,1,FRAMES,FRAMES)
        && (e.loads,e.load_successes,e.attempts,e.returns,e.successes,e.frames) == (4,4,12,12,12,32820)
        && (e.read_calls,e.slice_decodes,e.writes,e.roundtrips) == (2,4,4,4), "frozen success counts")?;
    e.stage = "complete";
    Ok(())
}

fn main() -> ExitCode {
    let initial = mxcsr();
    let guard = CallerMode::install(initial);
    let mut evidence = Evidence { initial_mxcsr: initial, ..Evidence::default() };
    let result = run(&mut evidence);
    drop(guard); evidence.final_mxcsr = mxcsr();
    evidence.error = result.err();
    if evidence.final_mxcsr != evidence.initial_mxcsr {
        match &mut evidence.error {
            Some(primary) => primary.push_str("; outer MXCSR restoration"),
            None => evidence.error = Some("outer MXCSR restoration".into()),
        }
    }
    let passed = evidence.error.is_none();
    let report = evidence.json(passed);
    let publication = if evidence.owned { write_new(&Path::new(OUTPUT).join("REPORT_01.json"), report.as_bytes(), REPORT_CAP) }
        else { Err("no owned output directory; report remains on stderr".into()) };
    if let Err(error) = publication {
        let fallback = format!("{{\"publication_error\":{},\"complete_report\":{}}}\n",quoted(&error),report);
        if fallback.len() <= REPORT_CAP + 4096 { eprint!("{fallback}"); }
        else { eprintln!("bounded complete report unavailable: {error}"); }
        return ExitCode::FAILURE;
    }
    let summary = format!("{{\"schema\":\"C118-wav-host-integration-summary-v1\",\"passed\":{passed},\"report\":{},\"processed_frames\":{},\"callback_successes\":{},\"actual_cli_end_to_end_verified\":false}}\n",
        quoted(&Path::new(OUTPUT).join("REPORT_01.json").to_string_lossy()),evidence.frames,evidence.successes);
    if summary.len() > STDOUT_CAP { return ExitCode::FAILURE; }
    print!("{summary}");
    if passed { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
