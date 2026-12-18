//! Paired timing on the four admitted mixed-table DLLs.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

#[path = "support/c248_callback_tails.rs"]
mod callback_tails;

use musicalqlang::{host::{Event, Instance, Module}, ir::Program, table_resource::sha256};
use std::{env, fs, hint::black_box, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf}, time::Instant};

const SOURCE: &str = include_str!("../docs/development/C238/mixed.aud");
const ALTERNATE: &str = include_str!("../docs/development/C231/alternate.aud");
const BLOCKS: [usize; 5] = [16, 64, 256, 1024, 4096];
const FRAMES: usize = 131_072;
const WARM_FRAMES: usize = 8192;
const PROOF_BLOCKS: usize = 4;
const ROUNDS: usize = 12;
const CORE: u32 = 4;
const RATE: f32 = 48_000.0;

struct Image {
    route: &'static str,
    backend: &'static str,
    variable: &'static str,
    len: u64,
    digest: &'static str,
}

const IMAGES: [Image; 4] = [
    Image { route: "ordinary", backend: "native", variable: "C243_ORDINARY_NATIVE", len: 5632,
        digest: "c23361a87c14ff240afd02379cff1bc3f91513ee7b4b280933b3e088b697a489" },
    Image { route: "ordinary", backend: "llvm", variable: "C243_ORDINARY_LLVM", len: 4608,
        digest: "24d6bed67984e149ec0c3ae1a9e4d4618dfc81f6b4da2e209b6b3b8cac14ce8e" },
    Image { route: "events", backend: "native", variable: "C243_EVENTS_NATIVE", len: 8704,
        digest: "cafb142433a8a242ff42a0a1434aa6c097fdcee355201d6910c27912edefdf54" },
    Image { route: "events", backend: "llvm", variable: "C243_EVENTS_LLVM", len: 7168,
        digest: "4d866c3f8374f150df63c09f8edf00828d751c3dd871387b19014ec66f880255" },
];

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThread() -> isize;
    fn GetCurrentProcessorNumber() -> u32;
    fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize;
    fn QueryThreadCycleTime(thread: isize, cycles: *mut u64) -> i32;
    fn QueryPerformanceCounter(ticks: *mut i64) -> i32;
    fn QueryPerformanceFrequency(ticks_per_second: *mut i64) -> i32;
}

struct Affinity { thread: isize, previous: usize }

impl Affinity {
    fn pin() -> Self {
        let thread = unsafe { GetCurrentThread() };
        let previous = unsafe { SetThreadAffinityMask(thread, 1usize << CORE) };
        assert_ne!(previous, 0, "worker affinity");
        let result = Self { thread, previous };
        result.verify();
        result
    }

    fn verify(&self) {
        assert_eq!(unsafe { GetCurrentProcessorNumber() }, CORE, "worker changed CPU");
    }

    fn cycles(&self) -> u64 {
        let mut cycles = 0;
        assert_ne!(unsafe { QueryThreadCycleTime(self.thread, &mut cycles) }, 0, "thread-cycle query");
        cycles
    }
}

impl Drop for Affinity {
    fn drop(&mut self) {
        unsafe { SetThreadAffinityMask(self.thread, self.previous); }
    }
}

fn hold(image: &Image) -> (PathBuf, fs::File) {
    let path = PathBuf::from(env::var_os(image.variable).unwrap());
    let report = PathBuf::from(env::var_os(format!("{}_ADMISSION", image.variable)).unwrap());
    assert!(path.is_absolute() && report.is_absolute());
    let report = fs::read_to_string(report).unwrap();
    assert_eq!(report.lines().next().and_then(|line| line.strip_prefix("sha256=")), Some(image.digest));
    let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
    assert_eq!(file.metadata().unwrap().len(), image.len);
    let mut bytes = Vec::with_capacity(image.len as usize);
    (&mut file).take(image.len + 1).read_to_end(&mut bytes).unwrap();
    assert_eq!(sha256(&bytes), image.digest, "image bytes before module load");
    (path, file)
}

fn schedule(block: usize) -> [Event; 4] {
    [(0, -0.75), (0, 0.25), (block / 2, 0.75), (block - 1, -0.5)]
        .map(|(offset, value)| Event { offset: offset as u32, index: 0, value })
}

fn pair(round: usize, slot: usize) -> (&'static str, [usize; 2]) {
    match (round + slot) % 3 {
        0 => ("matched", if round % 2 == 0 { [0, 1] } else { [1, 0] }),
        1 => ("native-control", [0, 0]),
        _ => ("llvm-control", [1, 1]),
    }
}

struct Workload {
    input: [Vec<f32>; 2],
    output: [Vec<f32>; 2],
    events: Vec<Event>,
    direct: bool,
}

impl Workload {
    fn new(block: usize, direct: bool) -> Self {
        Self::with_events(block, direct, schedule(block).into())
    }

    fn with_events(block: usize, direct: bool, events: Vec<Event>) -> Self {
        let left = (0..block).map(|i| (((i * 11 + 5) % 37) as i32 - 8) as f32 / 16.0).collect();
        let right = (0..block).map(|i| (((i * 13 + 3) % 133) as i32 - 66) as f32 / 32.0).collect();
        Self { input: [left, right], output: [vec![0.0; block], vec![0.0; block]], events, direct }
    }

    fn block(&self) -> usize { self.input[0].len() }

    fn process(&mut self, state: &mut Instance<'_>) -> i32 {
        let [left, right] = &mut self.output;
        let input = [&self.input[0][..], &self.input[1][..]];
        let output = &mut [&mut left[..], &mut right[..]];
        if self.direct { state.process_channels_events(&input, output, &self.events) }
        else { state.process_channels(&input, output) }
    }
}

fn prepared<'a>(module: &'a Module, path: &Path, program: &Program, block: usize) -> Instance<'a> {
    let state = module.instance(RATE, block as u32).unwrap();
    state.check_identity(program, path).unwrap();
    state
}

fn proof(module: &Module, path: &Path, program: &Program, io: &mut Workload) -> (Vec<u8>, Vec<u8>) {
    let block = io.block();
    let mut state = prepared(module, path, program, block);
    let mut pcm = Vec::with_capacity(PROOF_BLOCKS * block * 8);
    let state_words = program.state_bytes() / 4;
    let mut states = Vec::with_capacity(PROOF_BLOCKS * state_words * 4);
    for _ in 0..PROOF_BLOCKS {
        assert_eq!(io.process(&mut state), 0);
        pcm.extend(io.output.iter().flatten().flat_map(|x| x.to_bits().to_le_bytes()));
        assert_eq!(state.state_bits().len(), state_words);
        states.extend(state.state_bits().iter().flat_map(|word| word.to_le_bytes()));
    }
    (pcm, states)
}

fn time_arm(module: &Module, path: &Path, program: &Program, io: &mut Workload, affinity: &Affinity) -> (u64, u128) {
    let block = io.block();
    {
        let mut warm = prepared(module, path, program, block);
        for _ in 0..WARM_FRAMES / block { assert_eq!(io.process(&mut warm), 0); }
        black_box(&io.output);
    }
    let mut state = prepared(module, path, program, block);
    affinity.verify();
    let before = affinity.cycles();
    let start = Instant::now();
    let mut status = 0;
    for _ in 0..FRAMES / block { status |= io.process(&mut state); }
    let nanos = start.elapsed().as_nanos();
    let cycles = affinity.cycles().checked_sub(before).unwrap();
    affinity.verify();
    assert_eq!(status, 0);
    assert!(cycles > 0 && nanos > 0);
    black_box((&io.output, state.state_bits()));
    (cycles, nanos)
}

fn measure_pairs(
    modules: [&Module; 2], paths: [&Path; 2], labels: [&str; 2], program: &Program, io: &mut Workload, affinity: &Affinity,
    mut record: impl FnMut(usize, &str, [&str; 2], [(u64, u128); 2]),
) {
    for round in 0..ROUNDS {
        for slot in 0..3 {
            let (kind, order) = pair(round, slot);
            let readings = order.map(|i| time_arm(modules[i], paths[i], program, io, affinity));
            record(round, kind, order.map(|i| labels[i]), readings);
        }
    }
}

#[test]
fn paired_schedule_matches_all_cells() {
    for block in BLOCKS {
        assert_eq!((FRAMES % block, WARM_FRAMES % block), (0, 0));
        assert_eq!(schedule(block).map(|e| e.offset), [0, 0, block as u32 / 2, block as u32 - 1]);
    }
    let mut orders = [0; 2];
    for round in 0..ROUNDS {
        let pairs = [0, 1, 2].map(|i| pair(round, i));
        let matched = pairs.iter().find(|x| x.0 == "matched").unwrap();
        orders[matched.1[0]] += 1;
        for kind in ["matched", "native-control", "llvm-control"] {
            assert_eq!(pairs.iter().filter(|x| x.0 == kind).count(), 1);
        }
    }
    assert_eq!(orders, [6, 6]);
}

#[test]
#[ignore = "Requires admitted image leases and a fresh bounded timing plan"]
fn measure_held_mixed_stereo_images() {
    let leases = IMAGES.each_ref().map(hold);
    let modules = leases.each_ref().map(|(path, _lease)| unsafe { Module::load(path) }.unwrap());
    for (i, module) in modules.iter().enumerate() {
        let q = module.requirements();
        assert_eq!((q.state_bytes, q.input_count, q.output_count, q.parameter_count), (28, 2, 2, 1));
        assert_eq!(module.event_requirements().is_some(), i >= 2);
    }
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let affinity = Affinity::pin();
    let out = PathBuf::from(env::var_os("C243_CAPTURE").unwrap());
    assert!(out.is_absolute());
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(out).unwrap());
    writeln!(trace, "MQC243\t1\t{CORE}\t{FRAMES}\t{WARM_FRAMES}\t{PROOF_BLOCKS}").unwrap();
    for item in &IMAGES { writeln!(trace, "image\t{}\t{}\t{}", item.route, item.backend, item.digest).unwrap(); }
    for base in [0, 2] {
        for block in BLOCKS {
            let mut io = Workload::new(block, base != 0);
            let left = proof(&modules[base], &leases[base].0, &program, &mut io);
            let right = proof(&modules[base + 1], &leases[base + 1].0, &program, &mut io);
            assert!(left == right, "timing preflight differs for {} at {block}", IMAGES[base].route);
            writeln!(trace, "check\t{}\t{block}\t{}\t{}", IMAGES[base].route, sha256(&left.0), sha256(&left.1)).unwrap();
        }
    }
    trace.flush().unwrap();
    for base in [0, 2] {
        for block in BLOCKS {
            let mut io = Workload::new(block, base != 0);
            measure_pairs([&modules[base], &modules[base + 1]], [&leases[base].0, &leases[base + 1].0],
                ["native", "llvm"], &program, &mut io, &affinity, |round, kind, [a, b], [(c0, t0), (c1, t1)]| {
                    writeln!(trace, "pair\t{}\t{block}\t{round}\t{kind}\t{a}\t{b}\t{c0}\t{c1}\t{t0}\t{t1}", IMAGES[base].route).unwrap();
                });
        }
    }
    trace.flush().unwrap();
}

fn density_schedule(block: usize, count: usize) -> Vec<Event> {
    let event = |offset| Event { offset, index: 0, value: 0.5 };
    match count {
        0 => Vec::new(),
        1 => vec![event(0)],
        4 => schedule(block).map(|record| event(record.offset)).into(),
        n => {
            assert_eq!(n, block);
            (0..block as u32).map(event).collect()
        }
    }
}

#[test]
fn density_schedule_writes_only_the_prepared_gain() {
    for block in [16, 64] {
        for count in [0, 1, 4, block] {
            let events = density_schedule(block, count);
            assert_eq!(events.len(), count);
            assert!(events.iter().all(|event| event.index == 0 && event.value.to_bits() == 0.5f32.to_bits()
                && event.offset < block as u32));
            assert!(events.windows(2).all(|window| window[0].offset <= window[1].offset));
        }
    }
}

fn measure_density_grid(images: [&Image; 2], source: &str, schema: &str, destination: &str) {
    let program = musicalqlang::compile(source, None).unwrap();
    let leases = images.map(hold);
    let modules = leases.each_ref().map(|(path, _lease)| unsafe { Module::load(path) }.unwrap());
    for module in &modules {
        let q = module.requirements();
        assert_eq!(q.state_bytes as usize, program.state_bytes());
        assert_eq!((q.input_count, q.output_count, q.parameter_count), (2, 2, 1));
        assert!(module.event_requirements().is_some());
    }
    let affinity = Affinity::pin();
    let out = PathBuf::from(env::var_os(destination).unwrap());
    assert!(out.is_absolute());
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(out).unwrap());
    writeln!(trace, "{schema}\t1\t{CORE}\t{FRAMES}\t{WARM_FRAMES}\t{PROOF_BLOCKS}").unwrap();
    let labels = images.map(|image| image.backend);
    let control = labels.map(|label| format!("{label}-control"));
    for item in images { writeln!(trace, "image\t{}\t{}\t{}", item.route, item.backend, item.digest).unwrap(); }
    for block in [16, 64] {
        let mut first = None;
        for count in [0, 1, 4, block] {
            let mut io = Workload::with_events(block, true, density_schedule(block, count));
            let left = proof(&modules[0], &leases[0].0, &program, &mut io);
            let right = proof(&modules[1], &leases[1].0, &program, &mut io);
            assert!(left == right, "density preflight differs at {block} frames with {count} events");
            if let Some(previous) = &first {
                assert_eq!(previous, &left, "event count changed proof words");
            }
            writeln!(trace, "check\t{block}\t{count}\t{}\t{}", sha256(&left.0), sha256(&left.1)).unwrap();
            if first.is_none() { first = Some(left); }
        }
    }
    trace.flush().unwrap();
    for block in [16, 64] {
        for count in [0, 1, 4, block] {
            let mut io = Workload::with_events(block, true, density_schedule(block, count));
            measure_pairs([&modules[0], &modules[1]], [&leases[0].0, &leases[1].0], labels, &program, &mut io, &affinity,
                |round, kind, [a, b], [(c0, t0), (c1, t1)]| {
                    let kind = match kind {
                        "native-control" => control[0].as_str(),
                        "llvm-control" => control[1].as_str(),
                        _ => kind,
                    };
                    writeln!(trace, "pair\t{block}\t{count}\t{round}\t{kind}\t{a}\t{b}\t{c0}\t{c1}\t{t0}\t{t1}").unwrap();
                });
        }
    }
    trace.flush().unwrap();
}

#[test]
#[ignore = "Requires both admitted event image leases and a fresh timing plan"]
fn measure_held_event_densities() {
    measure_density_grid([&IMAGES[2], &IMAGES[3]], SOURCE, "MQC244", "C244_CAPTURE");
}

#[test]
#[ignore = "Requires the admitted callback-scoped candidate and baseline images"]
fn measure_held_callback_fp_densities() {
    let images = [
        Image { route: "events", backend: "candidate", variable: "C245_TIMING_CANDIDATE", len: 7168,
            digest: "a5a224dc78b2a47b62ae0c0685f3aa0a7b64cc6a5414e0291e5d42f2b06579ec" },
        Image { route: "events", backend: "baseline", variable: "C245_TIMING_BASELINE", len: 7168,
            digest: "4d866c3f8374f150df63c09f8edf00828d751c3dd871387b19014ec66f880255" },
    ];
    measure_density_grid(images.each_ref(), SOURCE, "MQC245T", "C245_TIMING_CAPTURE");
}

#[test]
#[ignore = "Requires the two admitted alternate images and exact C246 replay parity"]
fn measure_held_alternate_callback_fp_densities() {
    let images = [
        Image { route: "events", backend: "candidate", variable: "C246_CANDIDATE", len: 5632,
            digest: "dcdf4da932d5cd2e12965579031212cf9236c60ba9381a22de678bf6be2f5309" },
        Image { route: "events", backend: "baseline", variable: "C246_BASELINE", len: 5632,
            digest: "2a81ffe81c21865052a17e583b3507bc9ef68c3e2edba76f8200f558e9299923" },
    ];
    measure_density_grid(images.each_ref(), ALTERNATE, "MQC246T", "C246_TIMING_CAPTURE");
}

const C247_MIXED: [Image; 2] = [
        Image { route: "events", backend: "candidate", variable: "C247_LLVM", len: 7168,
            digest: "a5a224dc78b2a47b62ae0c0685f3aa0a7b64cc6a5414e0291e5d42f2b06579ec" },
        Image { route: "events", backend: "baseline", variable: "C247_NATIVE", len: 8704,
            digest: "cafb142433a8a242ff42a0a1434aa6c097fdcee355201d6910c27912edefdf54" },
];

const C247_ALTERNATE: [Image; 2] = [
        Image { route: "events", backend: "candidate", variable: "C247_LLVM", len: 5632,
            digest: "dcdf4da932d5cd2e12965579031212cf9236c60ba9381a22de678bf6be2f5309" },
        Image { route: "events", backend: "baseline", variable: "C247_NATIVE", len: 8192,
            digest: "066eb470f2aaa33da4dfe27e970c0ddd8cdf8a8a47f8b586e0128d783ed2a39b" },
];

#[test]
#[ignore = "Requires the C247 mixed input binding and a fresh bounded plan"]
fn measure_held_mixed_native_against_callback_fp() {
    measure_density_grid(C247_MIXED.each_ref(), SOURCE, "MQC247M", "C247_CAPTURE");
}

#[test]
#[ignore = "Requires the C247 signed-wrap input binding and a fresh bounded plan"]
fn measure_held_alternate_native_against_callback_fp() {
    measure_density_grid(C247_ALTERNATE.each_ref(), ALTERNATE, "MQC247A", "C247_CAPTURE");
}

fn qpc() -> i64 {
    let mut ticks = 0;
    assert_ne!(unsafe { QueryPerformanceCounter(&mut ticks) }, 0, "QPC query");
    ticks
}

fn elapsed_ticks(operation: impl FnOnce()) -> u64 {
    let begin = qpc();
    operation();
    u64::try_from(qpc().checked_sub(begin).unwrap()).expect("nondecreasing callback clock")
}

#[test]
#[ignore = "Requires a fresh clock-only bounded plan"]
fn measure_callback_clock_controls() {
    const EMPTY_SAMPLES: usize = 16_384;
    const DELAY_SAMPLES: usize = 32;
    let affinity = Affinity::pin();
    let mut frequency = 0i64;
    assert_ne!(unsafe { QueryPerformanceFrequency(&mut frequency) }, 0, "QPC frequency");
    assert!(frequency > 0);
    let mut empty = vec![0u64; EMPTY_SAMPLES];
    let mut delayed = [0u64; DELAY_SAMPLES];
    for ticks in &mut empty {
        *ticks = elapsed_ticks(|| { black_box(()); });
    }
    for ticks in &mut delayed {
        *ticks = elapsed_ticks(|| std::thread::sleep(std::time::Duration::from_millis(2)));
    }
    affinity.verify();
    let capture = PathBuf::from(env::var_os("C248_CLOCK_CAPTURE").unwrap());
    assert!(capture.is_absolute());
    let mut out = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
    out.write_all(b"MQC248C\x01").unwrap();
    for word in [CORE, EMPTY_SAMPLES as u32, DELAY_SAMPLES as u32] {
        out.write_all(&word.to_le_bytes()).unwrap();
    }
    out.write_all(&frequency.to_le_bytes()).unwrap();
    for ticks in empty.into_iter().chain(delayed) {
        out.write_all(&ticks.to_le_bytes()).unwrap();
    }
    out.flush().unwrap();
}
