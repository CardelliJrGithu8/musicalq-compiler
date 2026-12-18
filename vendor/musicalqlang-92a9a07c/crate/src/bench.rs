use crate::{
    accounting,
    backend::{remove_stale_artifacts, Backend, Llvm, LlvmPerFrame, FP_ENVIRONMENT, LLVM_VERSION, MAX_FRAMES, TARGET},
    host::{Event, Instance, Module, Process, ProcessEvents},
    ir::{module_f32, Program},
};
use std::{
    fs,
    hint::black_box,
    path::{Path, PathBuf},
    time::Instant,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reference {
    Gain,
    Leaky,
}

impl Reference {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "gain" => Some(Self::Gain),
            "leaky" => Some(Self::Leaky),
            _ => None,
        }
    }

    pub fn parameter(self) -> f32 {
        match self {
            Self::Gain => 0.25,
            Self::Leaky => 0.1,
        }
    }

    #[inline]
    pub fn process(self, state: &mut f32, parameter: f32, input: &[f32], output: &mut [f32]) -> i32 {
        if input.len() != output.len() || output.len() > MAX_FRAMES as usize {
            return 2;
        }
        match self {
            Self::Gain => {
                for (x, y) in input.iter().zip(output.iter_mut()) {
                    *y = *x * parameter;
                }
            }
            Self::Leaky => {
                for (x, y) in input.iter().zip(output.iter_mut()) {
                    *state = *state + parameter * (*x - *state);
                    *y = *state;
                }
            }
        }
        0
    }

    pub fn process_matched(self, state: &mut f32, parameter: f32, input: &[f32], output: &mut [f32]) -> i32 {
        if input.len() != output.len() || output.len() > MAX_FRAMES as usize {
            return 2;
        }
        match self {
            Self::Gain => {
                for (x, y) in input.iter().zip(output.iter_mut()) {
                    *y = module_f32("*", *x, parameter);
                }
            }
            Self::Leaky => {
                for (x, y) in input.iter().zip(output.iter_mut()) {
                    *state = module_f32("+", *state, module_f32("*", parameter, module_f32("-", *x, *state)));
                    *y = *state;
                }
            }
        }
        0
    }
}

#[repr(C)]
struct ReferenceState {
    z: f32,
    parameter: f32,
}

#[inline(always)]
unsafe fn reference_call(kind: Reference, state: *mut u32, input: *const f32, output: *mut f32, frames: u32) -> i32 {
    if frames > MAX_FRAMES {
        return 2;
    }
    let state = unsafe { &mut *state.cast::<ReferenceState>() };
    let frames = frames as usize;
    let (input, output) = unsafe { (std::slice::from_raw_parts(input, frames), std::slice::from_raw_parts_mut(output, frames)) };
    kind.process(&mut state.z, state.parameter, input, output)
}

unsafe extern "C" fn gain_reference(state: *mut u32, input: *const f32, output: *mut f32, frames: u32) -> i32 {
    unsafe { reference_call(Reference::Gain, state, input, output, frames) }
}

unsafe extern "C" fn leaky_reference(state: *mut u32, input: *const f32, output: *mut f32, frames: u32) -> i32 {
    unsafe { reference_call(Reference::Leaky, state, input, output, frames) }
}

pub fn caller_mxcsr() -> u32 {
    let mut mode = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &mut mode, options(nostack, preserves_flags)) };
    mode
}

#[inline(never)]
pub unsafe fn flushing_batch(process: Process, state: *mut u32, input: *const f32, output: *mut f32, frames: u32, calls: u64) -> i32 {
    let status: u32;
    unsafe {
        std::arch::asm!(
            "sub rsp, 48",
            "stmxcsr [rsp + 40]",
            "mov dword ptr [rsp + 36], {mode}",
            "ldmxcsr [rsp + 36]",
            "mov dword ptr [rsp + 32], 0",
            "test r15, r15",
            "jz 3f",
            "2:",
            "mov rcx, rdi",
            "mov rdx, r12",
            "mov r8, r13",
            "mov r9d, r14d",
            "call rsi",
            "or dword ptr [rsp + 32], eax",
            "dec r15",
            "jnz 2b",
            "3:",
            "ldmxcsr [rsp + 40]",
            "mov eax, dword ptr [rsp + 32]",
            "add rsp, 48",
            mode = const FP_ENVIRONMENT,
            in("rsi") process,
            in("rdi") state,
            in("r12") input,
            in("r13") output,
            in("r14") frames,
            inout("r15") calls => _,
            lateout("eax") status,
            clobber_abi("C"),
        );
    }
    status as i32
}

struct Call {
    process: Process,
    state: *mut u32,
    input: *const f32,
    output: *mut f32,
    frames: u32,
}

#[inline(never)]
fn time_latency(call: &Call, samples: &mut [u64]) -> i32 {
    let mut status = 0;
    for sample in samples.iter_mut() {
        let start = Instant::now();
        status |= unsafe { (black_box(call.process))(black_box(call.state), black_box(call.input), black_box(call.output), black_box(call.frames)) };
        *sample = start.elapsed().as_nanos() as u64;
    }
    status
}

#[inline(never)]
fn time_throughput(call: &Call, calls: usize) -> (i32, f64) {
    let mut status = 0;
    let start = Instant::now();
    for _ in 0..calls {
        status |= unsafe { (black_box(call.process))(black_box(call.state), black_box(call.input), black_box(call.output), black_box(call.frames)) };
    }
    (status, start.elapsed().as_nanos() as f64)
}

#[inline(never)]
fn time_flushing(call: &Call, calls: usize) -> (i32, f64) {
    let start = Instant::now();
    let status = unsafe { flushing_batch(call.process, call.state, call.input, call.output, call.frames, calls as u64) };
    (status, start.elapsed().as_nanos() as f64)
}

struct EventCall {
    process: ProcessEvents,
    state: *mut u32,
    input: *const f32,
    output: *mut f32,
    frames: u32,
    events: *const Event,
    count: u32,
}

#[inline(never)]
fn time_event_latency(call: &EventCall, samples: &mut [u64]) -> i32 {
    let mut status = 0;
    for sample in samples.iter_mut() {
        let start = Instant::now();
        status |= unsafe {
            (black_box(call.process))(black_box(call.state), black_box(call.input), black_box(call.output), black_box(call.frames), black_box(call.events), black_box(call.count))
        };
        *sample = start.elapsed().as_nanos() as u64;
    }
    status
}

#[inline(never)]
fn time_event_throughput(call: &EventCall, calls: usize) -> (i32, f64) {
    let mut status = 0;
    let start = Instant::now();
    for _ in 0..calls {
        status |= unsafe {
            (black_box(call.process))(black_box(call.state), black_box(call.input), black_box(call.output), black_box(call.frames), black_box(call.events), black_box(call.count))
        };
    }
    (status, start.elapsed().as_nanos() as f64)
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorNumber {
    group: u16,
    number: u8,
    reserved: u8,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
    fn GetCurrentProcessorNumberEx(number: *mut ProcessorNumber);
    fn GetSystemCpuSetInformation(information: *mut u8, length: u32, returned: *mut u32, process: *mut std::ffi::c_void, flags: u32) -> i32;
}

#[cfg(windows)]
fn qpc_frequency() -> Option<f64> {
    let mut frequency = 0i64;
    (unsafe { QueryPerformanceFrequency(&mut frequency) } != 0 && frequency > 0).then_some(frequency as f64)
}

#[cfg(not(windows))]
fn qpc_frequency() -> Option<f64> {
    None
}

#[cfg(windows)]
fn current_processor() -> (u16, u8) {
    let mut number = ProcessorNumber::default();
    unsafe { GetCurrentProcessorNumberEx(&mut number) };
    (number.group, number.number)
}

#[cfg(not(windows))]
fn current_processor() -> (u16, u8) {
    (0, 0)
}

#[cfg(windows)]
fn efficiency_classes() -> Vec<(u16, u8, u8)> {
    let mut length = 0u32;
    unsafe { GetSystemCpuSetInformation(std::ptr::null_mut(), 0, &mut length, std::ptr::null_mut(), 0) };
    if length == 0 {
        return Vec::new();
    }
    let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
    let bytes = buffer.as_mut_ptr().cast::<u8>();
    if unsafe { GetSystemCpuSetInformation(bytes, length, &mut length, std::ptr::null_mut(), 0) } == 0 {
        return Vec::new();
    }
    let data = unsafe { std::slice::from_raw_parts(bytes, length as usize) };
    let mut classes = Vec::new();
    let mut at = 0usize;
    while at + 24 <= data.len() {
        let size = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        let kind = u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap());
        if size < 24 {
            break;
        }
        if kind == 0 {
            classes.push((u16::from_le_bytes(data[at + 12..at + 14].try_into().unwrap()), data[at + 14], data[at + 18]));
        }
        at += size;
    }
    classes
}

#[cfg(not(windows))]
fn efficiency_classes() -> Vec<(u16, u8, u8)> {
    Vec::new()
}

fn timer_figures() -> (f64, f64) {
    const CALLS: u32 = 100_000;
    let start = Instant::now();
    for _ in 0..CALLS {
        black_box(Instant::now());
    }
    let access = start.elapsed().as_nanos() as f64 / CALLS as f64;
    let mut total = 0u128;
    for _ in 0..CALLS {
        let a = Instant::now();
        total += a.elapsed().as_nanos();
    }
    (access, total as f64 / CALLS as f64)
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03 | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn shuffle(&mut self, items: &mut [usize]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1);
            items.swap(i, j);
        }
    }
}

fn random_input(len: usize) -> Vec<f32> {
    let mut seed = 12345u32;
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            ((seed >> 8) as f32 / 8388608.0) - 1.0
        })
        .collect()
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn decode_rustflags(encoded: &str) -> Vec<&str> {
    encoded.split('\u{1f}').filter(|flag| !flag.is_empty()).collect()
}

fn normalize_rustflags(flags: &[&str]) -> Vec<String> {
    let mut normalized = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        let flag = flags[i];
        let codegen = if flag == "-C" || flag == "--codegen" {
            i += 1;
            flags.get(i).copied()
        } else {
            flag.strip_prefix("--codegen=").or_else(|| flag.strip_prefix("-C"))
        };
        normalized.push(match codegen {
            Some(option) => format!("-C {option}"),
            None => flag.to_string(),
        });
        i += 1;
    }
    normalized
}

struct ReferenceBuild {
    rustflags: Vec<&'static str>,
    configured: Vec<&'static str>,
    cpu_target: String,
    vectorizers: bool,
    as_configured: bool,
}

fn reference_build() -> ReferenceBuild {
    let rustflags = decode_rustflags(env!("MUSICALQLANG_RUSTFLAGS"));
    let configured = decode_rustflags(env!("MUSICALQLANG_CONFIGURED_RUSTFLAGS"));
    let actual = normalize_rustflags(&rustflags);
    let options: Vec<&str> = actual.iter().filter_map(|flag| flag.strip_prefix("-C ")).collect();
    let cpu_target = options
        .iter()
        .rev()
        .find_map(|option| option.strip_prefix("target-cpu="))
        .unwrap_or("default")
        .to_string();
    let vectorizers = !(options.contains(&"no-vectorize-loops") && options.contains(&"no-vectorize-slp"));
    let mut actual_set = actual.clone();
    actual_set.sort_unstable();
    actual_set.dedup();
    let mut configured_set = normalize_rustflags(&configured);
    configured_set.sort_unstable();
    configured_set.dedup();
    ReferenceBuild {
        rustflags,
        configured,
        cpu_target,
        vectorizers,
        as_configured: actual_set == configured_set,
    }
}

struct Measurement {
    samples: Vec<u64>,
    round_means: Vec<f64>,
    flushing_round_means: Vec<f64>,
    allocs: u64,
    frees: u64,
}

impl Measurement {
    fn new(capacity: usize) -> Self {
        Self { samples: vec![0; capacity], round_means: vec![], flushing_round_means: vec![], allocs: 0, frees: 0 }
    }

    fn json(&mut self, name: &str, frames: usize, resolution_ns: f64) -> String {
        self.samples.sort_unstable();
        let n = self.samples.len();
        let mean = self.samples.iter().map(|n| *n as f64).sum::<f64>() / n as f64;
        let percentile = |p: usize| self.samples[(n - 1) * p / 100];
        let below = (percentile(50) as f64) < resolution_ns;
        let shown = |p: usize| if below { "null".to_string() } else { percentile(p).to_string() };
        let throughput = self.round_means.iter().sum::<f64>() / self.round_means.len() as f64;
        let mut json = format!("{{\"variant\":\"{name}\",\"caller_mode\":\"ieee\",\"ns_per_frame\":{throughput},\"latency_mean_ns_per_frame\":{},\"block_mean_ns\":{mean},\"below_timer_resolution\":{below},\"block_p50_ns\":{},\"block_p95_ns\":{},\"block_p99_ns\":{},\"maximum_observed_block_ns\":{},\"latency_calls\":{n},\"rust_allocations\":{},\"rust_frees\":{},\"round_ns_per_frame\":{:?}}}", mean / frames as f64, shown(50), shown(95), shown(99), self.samples[n - 1], self.allocs, self.frees, self.round_means);
        if !self.flushing_round_means.is_empty() {
            let flushing = self.flushing_round_means.iter().sum::<f64>() / self.flushing_round_means.len() as f64;
            json.push_str(&format!(",{{\"variant\":\"{name}\",\"caller_mode\":\"flushing-batch\",\"ns_per_frame\":{flushing},\"round_ns_per_frame\":{:?}}}", self.flushing_round_means));
        }
        json
    }
}

#[derive(Clone, Debug)]
pub enum Comparison {
    Dce,
    Lowering,
    Dlls { baseline: PathBuf, candidate: PathBuf },
}

impl Comparison {
    fn report_suffix(&self) -> &'static str {
        match self {
            Self::Dce => "",
            Self::Lowering => "_lowering",
            Self::Dlls { .. } => "_dlls",
        }
    }
}

pub struct Options<'a> {
    pub reference: Option<&'a str>,
    pub rounds: usize,
    pub comparison: Comparison,
    pub seed: u64,
}

pub fn bench_names(processor: &str, comparison: &Comparison) -> Vec<String> {
    match comparison {
        Comparison::Dce => vec![format!("bench_{processor}_baseline"), format!("bench_{processor}_optimized")],
        Comparison::Lowering => vec![format!("bench_{processor}_per_frame"), format!("bench_{processor}_optimized")],
        Comparison::Dlls { .. } => vec![],
    }
}

pub fn bench_report(processor: &str, comparison: &Comparison) -> String {
    format!("bench_{processor}{}.json", comparison.report_suffix())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cell {
    Steady,
    Decay,
    Events(Pattern),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pattern {
    None,
    One,
    Eight,
    Every64,
    Dense,
}

impl Pattern {
    fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::One => "one",
            Self::Eight => "eight",
            Self::Every64 => "every64",
            Self::Dense => "dense",
        }
    }

    fn offsets(self, frames: usize) -> Vec<u32> {
        match self {
            Self::None => vec![],
            Self::One => vec![(frames / 2) as u32],
            Self::Eight => (0..8).map(|i| (i * frames / 8) as u32).collect(),
            Self::Every64 => (0..frames).step_by(64).map(|o| o as u32).collect(),
            Self::Dense => (0..frames as u32).collect(),
        }
    }
}

const GATE_CALLS: usize = 257;
const WARMUP_CALLS: usize = 256;
const RESOLUTION_TICKS: f64 = 10.0;

fn same(a: f32, b: f32) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

fn same_words(a: &[u32], b: &[u32]) -> bool {
    let nan = |w: u32| w & 0x7f80_0000 == 0x7f80_0000 && w & 0x007f_ffff != 0;
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y || (nan(*x) && nan(*y)))
}

#[repr(C, align(64))]
struct Aligned([f32; MAX_FRAMES as usize]);

struct Natives<'m> {
    timed: [Instance<'m>; 2],
    process: [Process; 2],
    process_events: [Option<ProcessEvents>; 2],
}

fn label_names(comparison: &Comparison) -> [&'static str; 2] {
    match comparison {
        Comparison::Dce => ["audio_pass_off", "audio_dce_on"],
        Comparison::Lowering => ["per_frame_lowering_dce_on", "hoisted_lowering_dce_on"],
        Comparison::Dlls { .. } => ["baseline_dll", "candidate_dll"],
    }
}

fn instances<'m>(modules: [&'m Module; 2], rate: f32, frames: u32, first: usize) -> Result<[Instance<'m>; 2], String> {
    let second = 1 - first;
    let a = modules[first].instance(rate, frames)?;
    let b = modules[second].instance(rate, frames)?;
    Ok(if first == 0 { [a, b] } else { [b, a] })
}

#[allow(clippy::too_many_arguments)]
fn gate(
    cell: Cell,
    modules: [&Module; 2],
    rate: f32,
    frames: usize,
    input: &[f32],
    events: &[Event],
    reference: Option<Reference>,
    labels: [&str; 2],
) -> Result<Option<(usize, usize)>, String> {
    let max = frames as u32;
    let mut native = [modules[0].instance(rate, max)?, modules[1].instance(rate, max)?];
    let mut flushed = [modules[0].instance(rate, max)?, modules[1].instance(rate, max)?];
    let mut split = modules[0].instance(rate, max)?;
    let mut out = [vec![0.0f32; frames], vec![0.0f32; frames]];
    let mut flushed_out = vec![0.0f32; frames];
    let mut split_out = vec![0.0f32; frames];
    let mut plain_out = vec![0.0f32; frames];
    let mut twin_out = vec![0.0f32; frames];
    let (mut plain, mut twin) = (0.0f32, 0.0f32);
    let silence = vec![0.0f32; frames];
    let mut first_difference = None;
    let parameter = reference.map(Reference::parameter).unwrap_or(0.0);
    for call in 0..GATE_CALLS {
        let x = if cell == Cell::Decay && call > 0 { &silence[..] } else { input };
        for v in 0..2 {
            let status = match cell {
                Cell::Events(_) => native[v].process_events(Some(x), &mut out[v], events),
                _ => native[v].process(Some(x), &mut out[v]),
            };
            if status != 0 {
                return Err(format!("benchmark gate: {} returned status {status}", labels[v]));
            }
            if !matches!(cell, Cell::Events(_)) {
                let process = unsafe { modules[v].exports() }.process;
                let status = unsafe { flushing_batch(process, flushed[v].raw_state(), x.as_ptr(), flushed_out.as_mut_ptr(), max, 1) };
                if status != 0 || flushed_out.iter().zip(&out[v]).any(|(a, b)| a.to_bits() != b.to_bits()) || flushed[v].state_bits() != native[v].state_bits() {
                    return Err(format!("{} called from a flushing-caller batch differs from the IEEE caller at gate call {call}", labels[v]));
                }
            }
        }
        if out[0].iter().zip(&out[1]).any(|(a, b)| !same(*a, *b)) || !same_words(native[0].state_bits(), native[1].state_bits()) {
            return Err(format!("native variant equivalence failed at gate call {call} (output or state words)"));
        }
        if let Cell::Events(_) = cell {
            if split.process_events_by_splitting(Some(x), &mut split_out, events) != 0 {
                return Err("benchmark gate: the split-call oracle failed".into());
            }
            if split_out.iter().zip(&out[0]).any(|(a, b)| !same(*a, *b)) || !same_words(split.state_bits(), native[0].state_bits()) {
                return Err(format!("the event export differs from block splitting with aud_set_param at gate call {call}"));
            }
            continue;
        }
        if let Some(r) = reference {
            r.process_matched(&mut twin, parameter, x, &mut twin_out);
            if twin_out.iter().zip(&out[0]).any(|(a, b)| !same(*a, *b)) {
                return Err(format!("the module_f32 twin of the independent reference differs at gate call {call}; refusing performance comparison"));
            }
            r.process(&mut plain, parameter, x, &mut plain_out);
            if let Some(frame) = plain_out.iter().zip(&out[0]).position(|(a, b)| !same(*a, *b)) {
                if cell == Cell::Steady {
                    return Err(format!("independent {} reference differs at gate call {call}, frame {frame}; refusing performance comparison", if r == Reference::Gain { "gain" } else { "leaky" }));
                }
                first_difference.get_or_insert((call, frame));
            }
        }
    }
    Ok(first_difference)
}

pub fn admit(program: &Program) -> Result<(), String> {
    crate::backend::admit_mono(program)?;
    crate::backend::require_ordinary(program)
}

#[allow(clippy::too_many_lines)]
pub fn benchmark(program: &Program, dir: &Path, options: &Options) -> Result<(), String> {
    admit(program)?;
    let rounds = options.rounds;
    if !(3..=31).contains(&rounds) {
        return Err("benchmark rounds must be 3..31".into());
    }
    let reference_name = options.reference.unwrap_or("none");
    let reference = match options.reference {
        Some(name) => Some(Reference::parse(name).ok_or("independent references: gain or leaky")?),
        None => None,
    };
    let provenance = reference_build();
    if !provenance.as_configured {
        eprintln!(
            "warning: the independent Rust reference was compiled with rustflags [{}], not the [{}] of .cargo/config.toml; the bench JSON records the flags actually used",
            provenance.rustflags.join(" "),
            provenance.configured.join(" ")
        );
    }
    let cpu_target = json_string(&provenance.cpu_target);
    let vectorizers = provenance.vectorizers;
    let rustflags = provenance.rustflags.iter().map(|flag| json_string(flag)).collect::<Vec<_>>().join(",");
    let as_configured = provenance.as_configured;
    let features = format!(
        "{{\"sse4.1\":{},\"avx\":{},\"avx2\":{},\"fma\":{}}}",
        cfg!(target_feature = "sse4.1"),
        cfg!(target_feature = "avx"),
        cfg!(target_feature = "avx2"),
        cfg!(target_feature = "fma")
    );
    let mut rng = Rng::new(options.seed);
    let mut optimized = program.clone();
    let removed = optimized.eliminate_dead().map_err(|e| e.to_string())?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("bench_{}.before.air", program.name)), program.dump()).map_err(|e| e.to_string())?;
    fs::write(dir.join(format!("bench_{}.after.air", program.name)), optimized.dump()).map_err(|e| e.to_string())?;
    let labels = label_names(&options.comparison);
    let (paths, lowerings, comparison_text, dlls_json) = match &options.comparison {
        Comparison::Dlls { baseline, candidate } => {
            let identical = fs::read(baseline).map_err(|e| format!("{}: {e}", baseline.display()))? == fs::read(candidate).map_err(|e| format!("{}: {e}", candidate.display()))?;
            let swapped = identical && rng.below(2) == 1;
            let paths = if swapped { [candidate.clone(), baseline.clone()] } else { [baseline.clone(), candidate.clone()] };
            let text = format!("{{\"baseline\":{},\"candidate\":{},\"byte_identical\":{identical},\"labels_swapped_by_seed\":{swapped}}}", json_string(&baseline.display().to_string()), json_string(&candidate.display().to_string()));
            (paths, ["external", "external"], "prebuilt module DLLs: baseline vs candidate", text)
        }
        comparison => {
            let lowering = matches!(comparison, Comparison::Lowering);
            let names = bench_names(&program.name, comparison);
            remove_stale_artifacts(dir, &names[0])?;
            remove_stale_artifacts(dir, &names[1])?;
            let baseline = if lowering {
                LlvmPerFrame.build(&optimized, dir, &names[0], 3, true)?
            } else {
                Llvm.build(program, dir, &names[0], 3, true)?
            };
            let built = Llvm.build(&optimized, dir, &names[1], 3, true)?;
            if lowering && (baseline.lowering != "per-frame" || built.lowering != "hoisted") {
                return Err(format!(
                    "lowering comparison needs a per-frame and a hoisted build; got {} and {} (fallback: {:?})",
                    baseline.lowering, built.lowering, built.fallback
                ));
            }
            if !lowering && baseline.lowering != built.lowering {
                return Err(format!("DCE comparison needs one lowering on both sides; got {} and {}", baseline.lowering, built.lowering));
            }
            (
                [baseline.library.clone().unwrap(), built.library.clone().unwrap()],
                [baseline.lowering, built.lowering],
                if lowering { "per-frame vs hoisted lowering, both DCE on" } else { "DCE off vs on, one lowering" },
                "null".to_string(),
            )
        }
    };
    let load_first = rng.below(2);
    let mut loaded: [Option<Module>; 2] = [None, None];
    for slot in [load_first, 1 - load_first] {
        loaded[slot] = Some(unsafe { Module::load(&paths[slot])? });
    }
    let [Some(a), Some(b)] = loaded else { unreachable!() };
    let modules = [&a, &b];
    for (module, path) in modules.iter().zip(&paths) {
        module.instance(48000.0, 1)?.check_identity(&optimized, path)?;
    }
    let events_available = modules.iter().all(|m| m.event_requirements().is_some()) && !optimized.params.is_empty();
    let caller = caller_mxcsr();
    let frequency = qpc_frequency();
    let resolution_ns = frequency.map_or(100.0, |f| 1e9 / f) * RESOLUTION_TICKS;
    let (instant_now_ns, back_to_back_ns) = timer_figures();
    let classes = efficiency_classes();
    let class_of = |(group, number): (u16, u8)| classes.iter().find(|c| c.0 == group && c.1 == number).map_or("null".to_string(), |c| c.2.to_string());
    let event_value = optimized.params.first().map_or(0.0, |p| f32::from_bits(p.initial.bits()));
    let mut cells: Vec<(Cell, f32, usize)> = Vec::new();
    for rate in [44100.0f32, 48000.0, 96000.0] {
        for frames in [1usize, 7, 32, 64, 127, 256] {
            cells.push((Cell::Steady, rate, frames));
        }
    }
    for frames in [64usize, 256] {
        cells.push((Cell::Decay, 48000.0, frames));
    }
    if events_available {
        for frames in [1usize, 7, 64, 256, 1024, 4096] {
            for pattern in [Pattern::None, Pattern::One, Pattern::Eight, Pattern::Every64, Pattern::Dense] {
                cells.push((Cell::Events(pattern), 48000.0, frames));
            }
        }
    }
    let mut timed_input = Box::new(Aligned([0.0; MAX_FRAMES as usize]));
    let mut timed_output = Box::new(Aligned([0.0; MAX_FRAMES as usize]));
    let mut rows = Vec::new();
    for (cell, rate, frames) in cells {
        let input = match cell {
            Cell::Decay => (0..frames).map(|i| if i == 0 { 1.0 } else { 0.0 }).collect(),
            _ => random_input(frames),
        };
        let events: Vec<Event> = match cell {
            Cell::Events(pattern) => pattern
                .offsets(frames)
                .into_iter()
                .enumerate()
                .map(|(i, offset)| Event { offset, index: 0, value: if i % 2 == 0 { event_value } else { event_value * 0.5 } })
                .collect(),
            _ => vec![],
        };
        let timed_reference = if cell == Cell::Steady { reference } else { None };
        let first_difference = gate(cell, modules, rate, frames, &input, &events, reference, labels)?;
        let scale = (256.0 / frames as f64).min(1.0);
        let latency_calls = ((2000.0 * scale) as usize).max(100);
        let throughput_calls = ((8192.0 * scale) as usize).max(256);
        let variants = if timed_reference.is_some() { 3 } else { 2 };
        let mut natives = Natives {
            timed: instances(modules, rate, frames as u32, rng.below(2))?,
            process: [unsafe { a.exports() }.process, unsafe { b.exports() }.process],
            process_events: [unsafe { a.exports() }.process_events, unsafe { b.exports() }.process_events],
        };
        let mut reference_state = ReferenceState { z: 0.0, parameter: timed_reference.map_or(0.0, Reference::parameter) };
        let reference_process: Process = match timed_reference {
            Some(Reference::Gain) => gain_reference,
            _ => leaky_reference,
        };
        let mut measurements: Vec<Measurement> = (0..variants).map(|_| Measurement::new(rounds * latency_calls)).collect();
        let mut orders = Vec::new();
        let mut processors = Vec::new();
        for round in 0..rounds {
            let mut order: Vec<usize> = (0..variants).collect();
            rng.shuffle(&mut order);
            processors.push(current_processor());
            let mut snapshots: [(Vec<f32>, Vec<u32>); 2] = [(vec![], vec![]), (vec![], vec![])];
            for &variant in &order {
                let state = if variant < 2 {
                    natives.timed[variant].reset();
                    natives.timed[variant].raw_state()
                } else {
                    reference_state.z = 0.0;
                    std::ptr::addr_of_mut!(reference_state).cast::<u32>()
                };
                let process = if variant < 2 { natives.process[variant] } else { reference_process };
                timed_input.0[..frames].copy_from_slice(&input);
                let call = Call { process, state, input: timed_input.0.as_ptr(), output: timed_output.0.as_mut_ptr(), frames: frames as u32 };
                let event_call = natives.process_events[variant.min(1)].map(|process| EventCall {
                    process,
                    state,
                    input: timed_input.0.as_ptr(),
                    output: timed_output.0.as_mut_ptr(),
                    frames: frames as u32,
                    events: events.as_ptr(),
                    count: events.len() as u32,
                });
                let mut status = 0;
                if cell == Cell::Decay {
                    status |= unsafe { (call.process)(call.state, call.input, call.output, call.frames) };
                    timed_input.0[..frames].fill(0.0);
                }
                let m = &mut measurements[variant];
                let samples = &mut m.samples[round * latency_calls..(round + 1) * latency_calls];
                let (throughput_status, throughput_ns, latency_status, flushing);
                accounting::begin();
                if let (Cell::Events(_), Some(event_call)) = (cell, &event_call) {
                    for _ in 0..WARMUP_CALLS {
                        status |= unsafe { (event_call.process)(event_call.state, event_call.input, event_call.output, event_call.frames, event_call.events, event_call.count) };
                    }
                    latency_status = time_event_latency(event_call, samples);
                    (throughput_status, throughput_ns) = time_event_throughput(event_call, throughput_calls);
                    flushing = None;
                } else {
                    for _ in 0..WARMUP_CALLS {
                        status |= unsafe { (call.process)(call.state, call.input, call.output, call.frames) };
                    }
                    latency_status = time_latency(&call, samples);
                    (throughput_status, throughput_ns) = time_throughput(&call, throughput_calls);
                    flushing = (variant < 2).then(|| time_flushing(&call, throughput_calls));
                }
                let (allocs, frees) = accounting::end();
                if status | latency_status | throughput_status | flushing.map_or(0, |f| f.0) != 0 {
                    return Err(format!("timed call of {} failed", if variant < 2 { labels[variant] } else { "the reference" }));
                }
                m.allocs += allocs;
                m.frees += frees;
                m.round_means.push(throughput_ns / throughput_calls as f64 / frames as f64);
                if let Some((_, ns)) = flushing {
                    m.flushing_round_means.push(ns / throughput_calls as f64 / frames as f64);
                }
                if variant < 2 {
                    snapshots[variant] = (timed_output.0[..frames].to_vec(), natives.timed[variant].state_bits().to_vec());
                }
            }
            let [(out_a, state_a), (out_b, state_b)] = &snapshots;
            if out_a.iter().zip(out_b).any(|(x, y)| !same(*x, *y)) || !same_words(state_a, state_b) {
                return Err(format!("native variants diverged over timed round {round} (final output or state words)"));
            }
            orders.push(format!("[{}]", order.iter().map(|v| format!("\"{}\"", if *v < 2 { labels[*v] } else { "independent_rust" })).collect::<Vec<_>>().join(",")));
        }
        let names: Vec<&str> = labels.iter().copied().chain(timed_reference.map(|_| "independent_rust")).collect();
        let values: Vec<String> = measurements.iter_mut().zip(&names).map(|(m, name)| m.json(name, frames, resolution_ns)).collect();
        let (cell_name, pattern) = match cell {
            Cell::Steady => ("steady", "none"),
            Cell::Decay => ("decay", "none"),
            Cell::Events(p) => ("events", p.name()),
        };
        let twin = match (cell, reference) {
            (Cell::Events(_), _) | (_, None) => String::new(),
            (_, Some(_)) => ",\"reference_twin\":\"bitwise equal over the gate sequence\"".to_string(),
        };
        let difference = match (cell, reference) {
            (Cell::Decay, Some(_)) => format!(",\"plain_reference_first_difference\":{}", first_difference.map_or("null".to_string(), |(c, f)| format!("{{\"call\":{c},\"frame\":{f}}}"))),
            _ => String::new(),
        };
        let processors_json: Vec<String> = processors.iter().map(|p| format!("{{\"group\":{},\"number\":{},\"efficiency_class\":{}}}", p.0, p.1, class_of(*p))).collect();
        rows.push(format!(
            "{{\"cell\":\"{cell_name}\",\"sample_rate\":{rate},\"frames\":{frames},\"pattern\":\"{pattern}\",\"events_per_call\":{},\"latency_calls\":{latency_calls},\"throughput_calls\":{throughput_calls}{twin}{difference},\"round_order\":[{}],\"round_processors\":[{}],\"measurements\":[{}]}}",
            events.len(),
            orders.join(","),
            processors_json.join(","),
            values.join(",")
        ));
    }
    let json = format!(
        "{{\"schema\":4,\"processor\":\"{}\",\"reference\":\"{reference_name}\",\"comparison\":\"{comparison_text}\",\"dlls\":{dlls_json},\"seed\":{},\"load_order\":[\"{}\",\"{}\"],\"llvm\":\"{LLVM_VERSION}\",\"rustc\":\"{}\",\"rustc_commit_hash\":\"{}\",\"rust_llvm\":\"{}\",\"target\":\"{TARGET}\",\"cpu_target\":{cpu_target},\"llvm_opt\":3,\"vectorizers\":{vectorizers},\"rustflags\":[{rustflags}],\"rustflags_as_configured\":{as_configured},\"rust_target_features\":{features},\"fast_math\":false,\"caller_mxcsr\":\"0x{caller:04X}\",\"caller_mxcsr_control\":\"0x{:04X}\",\"caller_modes\":\"ieee rows: the bench thread's own MXCSR, so against an IEEE caller each native call pays the D007 switch (stmxcsr and two ldmxcsr) and the independent Rust reference does not; flushing-batch rows: one asm block saves MXCSR, loads 0x{FP_ENVIRONMENT:04X}, makes every call of the batch and restores it, so the module skips its switch; batch throughput only\",\"timer\":{{\"source\":\"std::time::Instant (QueryPerformanceCounter)\",\"qpc_frequency_hz\":{},\"tick_ns\":{},\"instant_now_ns\":{instant_now_ns},\"back_to_back_mean_ns\":{back_to_back_ns},\"overhead_subtracted\":false,\"percentiles_null_below_ticks\":{RESOLUTION_TICKS}}},\"rounds\":{rounds},\"warmup_calls_per_round\":{WARMUP_CALLS},\"gate_calls\":{GATE_CALLS},\"timed_path\":\"one #[inline(never)] timing function per loop kind (latency, throughput, flushing batch; event latency, event throughput); every variant, the Rust reference included through an extern \\\"C\\\" shim, is one indirect call of the same signature; all variants share one 64-byte-aligned input and one output buffer\",\"built_lowerings\":[\"{}\",\"{}\"],\"removed_nodes\":{removed},\"state_bytes\":{},\"scratch_bytes\":0,\"latency_frames\":0,\"equivalence\":\"gated outside the timed region, per cell over {GATE_CALLS} calls: native A against native B on output and every state word, bitwise with NaN compared by class; each native against itself called from a flushing-caller batch, bitwise; on steady and decay cells a module_f32 twin of the independent reference, and on steady cells the plain Rust reference, against native A; event cells against host-side splitting with aud_set_param. After every timed round native A and B must agree on the final output and state words. Decay cells record where the plain IEEE reference first leaves the module's result.\",\"results\":[{}]}}\n",
        program.name,
        options.seed,
        labels[load_first],
        labels[1 - load_first],
        env!("MUSICALQLANG_RUSTC_RELEASE"),
        env!("MUSICALQLANG_RUSTC_COMMIT"),
        env!("MUSICALQLANG_RUSTC_LLVM"),
        caller & 0xFFC0,
        frequency.map_or("null".to_string(), |f| f.to_string()),
        frequency.map_or("null".to_string(), |f| (1e9 / f).to_string()),
        lowerings[0],
        lowerings[1],
        program.state_bytes(),
        rows.join(",\n")
    );
    let out = dir.join(bench_report(&program.name, &options.comparison));
    fs::write(&out, json).map_err(|e| e.to_string())?;
    println!("native benchmark complete: {}; DCE removed {removed}; all gated comparisons passed; maximum is observed, not a WCET bound", out.display());
    Ok(())
}
