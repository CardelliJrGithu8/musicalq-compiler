use super::{
    density_schedule, elapsed_ticks, hold, pair, prepared, proof, qpc, Affinity, Image,
    QueryPerformanceFrequency, Workload, ALTERNATE, C247_ALTERNATE, C247_MIXED, CORE, ROUNDS,
    SOURCE, WARM_FRAMES,
};
use musicalqlang::{host::{Instance, Module}, table_resource::sha256};
use std::{
    env, fs, hint::black_box, io::Write, path::PathBuf,
    sync::{atomic::{AtomicBool, AtomicU64, Ordering}, mpsc, Arc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const SAMPLES: usize = 4096;
const CAPTURE_BYTES: usize = 5_515_860;
const WORKER_LIMIT: Duration = Duration::from_secs(12);

struct Contender {
    stop: Arc<AtomicBool>,
    batches: Arc<AtomicU64>,
    task: JoinHandle<bool>,
}

impl Contender {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let batches = Arc::new(AtomicU64::new(0));
        let (ready, start) = mpsc::sync_channel(0);
        let worker_stop = Arc::clone(&stop);
        let worker_batches = Arc::clone(&batches);
        let task = thread::spawn(move || {
            let affinity = Affinity::pin();
            let deadline = Instant::now() + WORKER_LIMIT;
            ready.send(()).unwrap();
            let mut word = 1u64;
            while !worker_stop.load(Ordering::Acquire) && Instant::now() < deadline {
                for _ in 0..2048 {
                    word = black_box(word).rotate_left(13).wrapping_mul(0x5851_f42d_4c95_7f2d);
                }
                worker_batches.fetch_add(1, Ordering::Relaxed);
            }
            affinity.verify();
            Instant::now() < deadline
        });
        start.recv_timeout(Duration::from_secs(2)).unwrap();
        Self { stop, batches, task }
    }

    fn progress(&self) -> u64 {
        self.batches.load(Ordering::Relaxed)
    }

    fn finish(self) -> u64 {
        self.stop.store(true, Ordering::Release);
        assert!(self.task.join().unwrap(), "contender reached its time limit");
        let batches = self.batches.load(Ordering::Relaxed);
        assert!(batches > 0, "contender made no progress");
        batches
    }
}

fn record_words(buffer: &mut Vec<u8>, words: impl IntoIterator<Item = u32>) {
    for word in words {
        buffer.extend_from_slice(&word.to_le_bytes());
    }
}

fn record_ticks(buffer: &mut Vec<u8>, ticks: &[u64]) {
    for tick in ticks {
        buffer.extend_from_slice(&tick.to_le_bytes());
    }
}

fn measure_arm(state: &mut Instance<'_>, workload: &mut Workload, ticks: &mut [u64]) -> String {
    assert_eq!(state.reset(), 0);
    for _ in 0..WARM_FRAMES / workload.block() {
        assert_eq!(workload.process(state), 0);
    }
    assert_eq!(state.reset(), 0);
    let mut status = 0;
    for tick in ticks {
        *tick = elapsed_ticks(|| status |= workload.process(state));
    }
    assert_eq!(status, 0);
    let checkpoint = workload.output.iter().flatten().map(|sample| sample.to_bits())
        .chain(state.state_bits().iter().copied()).flat_map(u32::to_le_bytes).collect::<Vec<_>>();
    sha256(&checkpoint)
}

#[test]
#[ignore = "Requires the admitted C247 images, C248 controls, and a fresh bounded plan"]
fn measure_callback_tails() {
    let (workload_code, block, events, images, source) = match env::var("C248_CELL").unwrap().as_str() {
        "mixed-four" => (0, 16, 4, &C247_MIXED, SOURCE),
        "mixed-dense" => (1, 64, 64, &C247_MIXED, SOURCE),
        "alternate-dense" => (2, 64, 64, &C247_ALTERNATE, ALTERNATE),
        _ => panic!("unknown callback timing cell"),
    };
    let order = match env::var("C248_ORDER").unwrap().as_str() {
        "idle-first" => [0u32, 1],
        "busy-first" => [1u32, 0],
        _ => panic!("unknown contention order"),
    };
    let capture = PathBuf::from(env::var_os("C248_CAPTURE").unwrap());
    assert!(capture.is_absolute() && !capture.exists());
    let program = musicalqlang::compile(source, None).unwrap();
    let leases = images.each_ref().map(hold);
    let modules = leases.each_ref().map(|(path, _lease)| unsafe { Module::load(path) }.unwrap());
    let [candidate, baseline] = modules.each_ref().map(|module| {
        let require = module.requirements();
        assert_eq!(require.state_bytes as usize, program.state_bytes());
        assert_eq!((require.input_count, require.output_count, require.parameter_count), (2, 2, 1));
        assert!(module.event_requirements().is_some());
        unsafe { module.exports() }.process_channels_events.unwrap() as usize
    });
    assert_ne!(candidate, baseline);

    let affinity = Affinity::pin();
    let mut frequency = 0i64;
    assert_ne!(unsafe { QueryPerformanceFrequency(&mut frequency) }, 0);
    assert!(frequency > 0);
    let mut workload = Workload::with_events(block, true, density_schedule(block, events));
    let mut instances = [0, 1].map(|i| prepared(&modules[i], &leases[i].0, &program, block));
    let mut ticks = vec![0u64; SAMPLES];
    let mut output = Vec::with_capacity(CAPTURE_BYTES);
    output.extend_from_slice(b"MQC248T\x01");
    record_words(&mut output, [CORE, workload_code, block as u32, events as u32,
        SAMPLES as u32, ROUNDS as u32, order[0]]);
    output.extend_from_slice(&frequency.to_le_bytes());
    for image in images {
        output.extend_from_slice(image.digest.as_bytes());
    }

    for condition in order {
        record_words(&mut output, [condition]);
        let worker_receipt = output.len();
        record_ticks(&mut output, &[0, 0]);
        let worker = (condition == 1).then(Contender::start);
        let begin = qpc();
        let checks = [0, 1].map(|i| proof(&modules[i], &leases[i].0, &program, &mut workload));
        assert_eq!(checks[0], checks[1]);
        output.extend_from_slice(sha256(&checks[0].0).as_bytes());
        output.extend_from_slice(sha256(&checks[0].1).as_bytes());

        for round in 0..ROUNDS {
            record_words(&mut output, [round as u32]);
            for tick in &mut ticks {
                *tick = elapsed_ticks(|| { black_box(()); });
            }
            record_ticks(&mut output, &ticks);
            for slot in 0..3 {
                let (_, order) = pair(round, slot);
                record_words(&mut output, [((round + slot) % 3) as u32, order[0] as u32, order[1] as u32]);
                for backend in order {
                    let digest = measure_arm(&mut instances[backend], &mut workload, &mut ticks);
                    output.extend_from_slice(digest.as_bytes());
                    record_ticks(&mut output, &ticks);
                }
                affinity.verify();
            }
            record_ticks(&mut output, &[worker.as_ref().map_or(0, Contender::progress)]);
        }
        let elapsed = u64::try_from(qpc().checked_sub(begin).unwrap()).unwrap();
        let batches = worker.map_or(0, Contender::finish);
        output[worker_receipt..worker_receipt + 8].copy_from_slice(&batches.to_le_bytes());
        output[worker_receipt + 8..worker_receipt + 16].copy_from_slice(&elapsed.to_le_bytes());
    }
    assert_eq!(output.len(), CAPTURE_BYTES);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap();
    file.write_all(&output).unwrap();
    file.flush().unwrap();
}
