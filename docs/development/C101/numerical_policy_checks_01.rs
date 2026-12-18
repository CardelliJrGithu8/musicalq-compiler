use musicalqcompiler::{numerics, plan::FP_MODE, LANGUAGE_REVISION};
use std::fmt::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[cfg(not(target_arch = "x86_64"))]
compile_error!("C101 policy checks require the admitted x86_64 target");

const MODES: [u32; 6] = [0x1f80, 0x9fc0, 0x3f80, 0x5f80, 0x7f80, 0x9fe5];
const EXPECTED: &str = include_str!("POLICY_EXPECTED_01.json");
const POLICY_ID: &str = "musicalq.scalar.windows-x64-sse2";
const REVISION: &str = "55551872c837bba9b8aef4390ea86ed459f607aa";

fn mxcsr() -> u32 {
    let mut word = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut word, options(nostack, preserves_flags)); }
    word
}

fn set_mxcsr(word: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &word, options(nostack)); }
}

struct ModeGuard(u32);

impl ModeGuard {
    fn install(word: u32) -> Self {
        let previous = mxcsr();
        set_mxcsr(word);
        Self(previous)
    }
}

impl Drop for ModeGuard {
    fn drop(&mut self) { set_mxcsr(self.0); }
}

fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn word(value: Option<u32>) -> String {
    value.map_or_else(|| "null".into(), |value| value.to_string())
}

fn main() {
    let mut failures = 0usize;
    let mut failed_observations = 0usize;
    let mut panic_observations = 0usize;
    let mut report_reads_completed = 0usize;
    let mut policy_calls_started = 0usize;
    let expected = EXPECTED.strip_suffix('\n').unwrap_or(EXPECTED);
    for mode in MODES {
        let outer_before = mxcsr();
        let mut before = None;
        let mut after = None;
        let mut id = None;
        let mut version = None;
        let mut schema_version = None;
        let mut fp_mode = None;
        let mut actual = None;
        let captured = catch_unwind(AssertUnwindSafe(|| {
            let _mode = ModeGuard::install(mode);
            before = Some(mxcsr());
            policy_calls_started += 1;
            let policy = numerics::policy();
            id = Some(policy.policy_id());
            version = Some(policy.policy_version());
            schema_version = Some(policy.schema_version());
            fp_mode = Some(policy.fp_mode());
            actual = Some(policy.json());
            after = Some(mxcsr());
        }));
        let outer_after = mxcsr();
        let mut errors = Vec::new();
        let panicked = captured.is_err();
        if panicked { panic_observations += 1; errors.push("panic-during-policy-metadata-read"); }
        if before != Some(mode) { errors.push("caller-mode-not-installed"); }
        if after != before || after.is_none() { errors.push("caller-mxcsr-changed-or-unobserved"); }
        if outer_after != outer_before { errors.push("outer-mxcsr-not-restored"); }
        if id != Some(POLICY_ID) { errors.push("policy-id-mismatch"); }
        if version != Some(1) { errors.push("policy-version-mismatch"); }
        if schema_version != Some(1) { errors.push("schema-version-mismatch"); }
        if fp_mode != Some(FP_MODE) || fp_mode != Some(0x9fc0) { errors.push("fp-mode-mismatch"); }
        if LANGUAGE_REVISION != REVISION { errors.push("language-revision-mismatch"); }
        if actual.as_deref() != Some(expected) { errors.push("report-json-bytes-mismatch"); }
        if actual.is_some() { report_reads_completed += 1; }
        failures += errors.len();
        if !errors.is_empty() { failed_observations += 1; }
        let errors_json = errors.iter().map(|value| quoted(value)).collect::<Vec<_>>().join(",");
        let report = actual.as_deref().map_or_else(|| "null".into(), quoted);
        let id = id.map_or_else(|| "null".into(), quoted);
        println!(concat!(
            "{{\"schema\":\"C101-policy-harness-v1\",\"kind\":\"policy-observation\",",
            "\"caller_mxcsr\":{},\"outer_before\":{},\"before\":{},\"after\":{},\"outer_after\":{},",
            "\"policy_id\":{},\"policy_version\":{},\"schema_version\":{},\"fp_mode\":{},",
            "\"plan_fp_mode\":{},\"language_revision\":{},\"report_json\":{},",
            "\"panicked\":{},\"failures\":[{}],\"source_compiles\":0,\"plan_lowers\":0,",
            "\"model_calls\":0,\"generated_DSP_executions\":0,\"runtime_qualification\":false}}"
        ), mode, outer_before, word(before), word(after), outer_after, id, word(version),
           word(schema_version), word(fp_mode), FP_MODE, quoted(LANGUAGE_REVISION), report,
           panicked, errors_json);
    }
    let passed = failures == 0 && report_reads_completed == 6 && policy_calls_started == 6;
    println!(concat!(
        "{{\"schema\":\"C101-policy-harness-v1\",\"kind\":\"summary\",\"status\":{},",
        "\"observations\":6,\"expected_observations\":6,\"policy_calls_started\":{},",
        "\"report_reads_completed\":{},\"failed_observations\":{},\"failures\":{},",
        "\"panic_observations\":{},\"source_compiles\":0,\"plan_lowers\":0,",
        "\"model_calls\":0,\"generated_DSP_executions\":0,\"runtime_qualification\":false}}"
    ), quoted(if passed { "C101_POLICY_LIBRARY_PASS" } else { "C101_POLICY_LIBRARY_FAILED" }),
       policy_calls_started, report_reads_completed, failed_observations, failures, panic_observations);
    if !passed { std::process::exit(1); }
}
