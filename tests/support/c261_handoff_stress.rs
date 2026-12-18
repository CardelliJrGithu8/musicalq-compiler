use super::{caller_mode, hold, set_caller_mode, Event, Module, EVENTS, ORDINARY, SOURCE};
use musicalqcompiler::public_handoff::{
    boundary::{connection, Receipt, Slot},
    worker_queue::{BuildQueue, Completion},
    BuildRequest, Handoff, PreparedBuild,
};
use std::{
    env,
    fs::OpenOptions,
    io::{BufWriter, Write},
    path::PathBuf,
    sync::mpsc::sync_channel,
    thread,
    time::{Duration, Instant},
};

#[path = "c267_isolated_handoff.rs"]
mod c267;

const BLOCKS: usize = 384;
const FRAMES: usize = 64;
const SWITCH_EVERY: usize = 16;
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const GAIN: [Event; 3] = [
    Event {
        offset: 0,
        index: 0,
        value: -0.75,
    },
    Event {
        offset: 0,
        index: 0,
        value: 0.25,
    },
    Event {
        offset: 31,
        index: 0,
        value: 0.75,
    },
];

struct Record {
    scheduled: u64,
    entered: u64,
    returned: u64,
    slot: Slot,
    status: i32,
    mode: u32,
    before: [u32; 7],
    after: [u32; 7],
    pcm: [[f32; FRAMES]; 2],
}

struct BuildOutcome {
    started: u64,
    finished: u64,
    artifact: Box<PreparedBuild>,
}

fn as_ns(duration: Duration) -> u64 {
    duration.as_nanos().try_into().unwrap()
}

fn slot_for(block: usize) -> Slot {
    if block / SWITCH_EVERY % 2 == 0 {
        Slot::First
    } else {
        Slot::Second
    }
}

fn run_arm(
    origin: Instant,
    [ordinary, events]: [&Module; 2],
    inputs: &[[[f32; FRAMES]; 2]],
    request: Option<BuildRequest>,
    after_first: impl FnOnce(),
) -> (Vec<Record>, Option<BuildOutcome>) {
    let mut first = ordinary.instance(48_000.0, FRAMES as u32).unwrap();
    let mut second = events.instance(48_000.0, FRAMES as u32).unwrap();
    let (mut control, mut selector) = connection(Slot::First);
    let (publish, await_request) = sync_channel(0);
    let (published, await_publication) = sync_channel(0);
    let producer = thread::spawn(move || {
        let mut pending = None;
        while let Ok(slot) = await_request.recv() {
            assert_eq!(control.take_receipt(), pending.map(Receipt::Selected));
            control.request(slot).unwrap();
            pending = Some(slot);
            published.send(()).unwrap();
        }
        assert_eq!(control.take_receipt(), pending.map(Receipt::Selected));
    });
    let mut records = Vec::with_capacity(inputs.len());
    let worker = request.map(|request| {
        let (ready, await_ready) = sync_channel(0);
        let worker = thread::spawn(move || {
            ready.send(()).unwrap();
            let started = as_ns(origin.elapsed());
            let artifact = request.build().unwrap();
            let finished = as_ns(origin.elapsed());
            BuildOutcome {
                started,
                finished,
                artifact,
            }
        });
        await_ready.recv().unwrap();
        worker
    });

    let beginning = Instant::now() + Duration::from_millis(5);
    let mut after_first = Some(after_first);
    for (block, input) in inputs.iter().enumerate() {
        if block != 0 && block % SWITCH_EVERY == 0 {
            publish.send(slot_for(block)).unwrap();
            await_publication.recv().unwrap();
        }
        let due =
            beginning + Duration::from_nanos(block as u64 * 1_000_000_000 * FRAMES as u64 / 48_000);
        while let Some(remaining) = due.checked_duration_since(Instant::now()) {
            if remaining.is_zero() {
                break;
            }
            thread::sleep(remaining);
        }
        let mut pcm = [[f32::from_bits(0x7fc0_2390); FRAMES]; 2];
        let [left, right] = &mut pcm;
        let in_slices = [&input[0][..], &input[1][..]];
        let mut out_slices = [&mut left[..], &mut right[..]];
        let previous = [
            first.state_bits().try_into().unwrap(),
            second.state_bits().try_into().unwrap(),
        ];
        let prior_mode = caller_mode();
        set_caller_mode(MODES[block % MODES.len()]);
        let entered = as_ns(origin.elapsed());
        let slot = selector.begin_callback();
        let status = match slot {
            Slot::First => first.process_channels(&in_slices, &mut out_slices),
            Slot::Second => second.process_channels_events(&in_slices, &mut out_slices, &GAIN),
        };
        let returned = as_ns(origin.elapsed());
        let mode = caller_mode();
        set_caller_mode(prior_mode);
        let (before, after) = match slot {
            Slot::First => (previous[0], first.state_bits()),
            Slot::Second => (previous[1], second.state_bits()),
        };
        records.push(Record {
            scheduled: as_ns(due.duration_since(origin)),
            entered,
            returned,
            slot,
            status,
            mode,
            before,
            after: after.try_into().unwrap(),
            pcm,
        });
        if let Some(notify) = after_first.take() {
            notify();
        }
    }
    drop(publish);
    producer.join().unwrap();
    (records, worker.map(|worker| worker.join().unwrap()))
}

fn make_inputs(blocks: usize) -> Vec<[[f32; FRAMES]; 2]> {
    (0..blocks)
        .map(|block| {
            let fraction = std::array::from_fn(|i| {
                ((((block * FRAMES + i) * 11 + 5) % 37) as i32 - 8) as f32 / 16.0
            });
            let phase = std::array::from_fn(|i| {
                ((((block * FRAMES + i) * 13 + 3) % 133) as i32 - 66) as f32 / 32.0
            });
            [fraction, phase]
        })
        .collect()
}

fn write_arm(out: &mut impl Write, records: &[Record]) {
    for record in records {
        for time in [record.scheduled, record.entered, record.returned] {
            out.write_all(&time.to_le_bytes()).unwrap();
        }
        let role = if record.slot == Slot::First { 1 } else { 2 };
        let samples = record.pcm.iter().flatten().map(|sample| sample.to_bits());
        for word in [role, record.status as u32, record.mode]
            .into_iter()
            .chain(record.before)
            .chain(record.after)
            .chain(samples)
        {
            out.write_all(&word.to_le_bytes()).unwrap();
        }
    }
}

#[test]
#[ignore = "requires C261 reviewed linked images, tool bindings and bounded native build plan"]
fn paced_native_callbacks_continue_during_a_real_compiler_build() {
    let directory = PathBuf::from(env::var_os("C255_HELD").unwrap());
    let ordinary_path = directory.join("staged-ordinary.dll");
    let events_path = directory.join("staged-events.dll");
    let _ordinary_hold = hold(&ordinary_path, ORDINARY).unwrap();
    let _events_hold = hold(&events_path, EVENTS).unwrap();
    let ordinary = unsafe { Module::load(&ordinary_path) }.unwrap();
    let events = unsafe { Module::load(&events_path) }.unwrap();
    let inputs = make_inputs(BLOCKS);
    let origin = Instant::now();
    let (quiet, _) = run_arm(origin, [&ordinary, &events], &inputs, None, || {});
    let output_dir = PathBuf::from(env::var_os("C261_BUILD").unwrap());
    let mut handoff = Handoff::default();
    let request = handoff
        .select(
            musicalqlang::compile(SOURCE, None).unwrap(),
            output_dir,
            false,
        )
        .unwrap();
    let (compiling, outcome) = run_arm(origin, [&ordinary, &events], &inputs, Some(request), || {});
    let BuildOutcome {
        started,
        finished,
        artifact,
    } = outcome.unwrap();
    assert_eq!(artifact.image_sha256(), ORDINARY);
    assert_eq!(artifact.image(), std::fs::read(&ordinary_path).unwrap());
    assert!(handoff.publish(artifact).is_ok());
    assert_eq!(handoff.take_ready().unwrap().image_sha256(), ORDINARY);

    let mut capture = BufWriter::new(
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(env::var_os("C261_CAPTURE").unwrap())
            .unwrap(),
    );
    capture.write_all(b"MQC261\0\x01").unwrap();
    capture.write_all(ORDINARY.as_bytes()).unwrap();
    capture.write_all(EVENTS.as_bytes()).unwrap();
    for time in [started, finished] {
        capture.write_all(&time.to_le_bytes()).unwrap();
    }
    write_arm(&mut capture, &quiet);
    write_arm(&mut capture, &compiling);
    capture.flush().unwrap();
    capture.get_ref().sync_all().unwrap();
}

const BURST_BLOCKS: usize = 1024;
const OVERWRITTEN_EDITS: usize = 24;

fn collect_worker(queue: &mut BuildQueue) -> Completion {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(receipt) = queue.poll() {
            return receipt;
        }
        assert!(Instant::now() < deadline, "build result did not arrive");
        thread::sleep(Duration::from_millis(1));
    }
}

fn run_edit_burst(origin: Instant, root: PathBuf) -> [[u64; 2]; 3] {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let mut queue = BuildQueue::default();
    let mut intervals = [[0; 2]; 3];

    let occupied = root.join("occupied");
    std::fs::create_dir(&occupied).unwrap();
    std::fs::write(occupied.join("owner.txt"), b"retained").unwrap();
    queue
        .submit(program.clone(), occupied.clone(), false)
        .unwrap();
    intervals[0][0] = as_ns(origin.elapsed());
    assert!(queue.start_next().unwrap());
    let Completion::Failed(message) = collect_worker(&mut queue) else {
        panic!("expected existing-output refusal");
    };
    intervals[0][1] = as_ns(origin.elapsed());
    assert!(message.contains("occupied"));
    assert_eq!(
        std::fs::read(occupied.join("owner.txt")).unwrap(),
        b"retained"
    );
    assert!(queue.take_ready().is_none());

    queue
        .submit(program.clone(), root.join("superseded"), false)
        .unwrap();
    intervals[1][0] = as_ns(origin.elapsed());
    assert!(queue.start_next().unwrap());
    for edit in 0..OVERWRITTEN_EDITS {
        queue
            .submit(
                program.clone(),
                root.join(format!("edit-{edit:02}")),
                edit % 2 == 0,
            )
            .unwrap();
        assert!(!queue.start_next().unwrap());
    }
    queue.submit(program, root.join("latest"), true).unwrap();
    assert!(!queue.start_next().unwrap());
    assert_eq!(collect_worker(&mut queue), Completion::Superseded);
    intervals[1][1] = as_ns(origin.elapsed());
    assert!(queue.take_ready().is_none());
    assert!((0..OVERWRITTEN_EDITS).all(|edit| !root.join(format!("edit-{edit:02}")).exists()));

    intervals[2][0] = as_ns(origin.elapsed());
    assert!(queue.start_next().unwrap());
    assert_eq!(collect_worker(&mut queue), Completion::Ready);
    intervals[2][1] = as_ns(origin.elapsed());
    let artifact = queue.take_ready().unwrap();
    assert!(artifact.events());
    assert_eq!(artifact.image_sha256(), EVENTS);
    assert!(queue.take_ready().is_none());
    assert!(!queue.start_next().unwrap());
    intervals
}

#[test]
#[ignore = "requires C263 reviewed linked images, LLVM tool bindings and bounded edit-burst plan"]
fn newest_edit_publishes_during_paced_native_callbacks() {
    let directory = PathBuf::from(env::var_os("C255_HELD").unwrap());
    let ordinary_path = directory.join("staged-ordinary.dll");
    let events_path = directory.join("staged-events.dll");
    let _ordinary_hold = hold(&ordinary_path, ORDINARY).unwrap();
    let _events_hold = hold(&events_path, EVENTS).unwrap();
    let ordinary = unsafe { Module::load(&ordinary_path) }.unwrap();
    let events = unsafe { Module::load(&events_path) }.unwrap();
    let inputs = make_inputs(BURST_BLOCKS);
    let origin = Instant::now();
    let (quiet, _) = run_arm(origin, [&ordinary, &events], &inputs, None, || {});

    let root = PathBuf::from(env::var_os("C263_BUILDS").unwrap());
    std::fs::create_dir(&root).unwrap();
    let (first_callback, wait_for_first) = sync_channel(0);
    let editor = thread::spawn(move || {
        wait_for_first.recv().unwrap();
        run_edit_burst(origin, root)
    });
    let (burst, _) = run_arm(origin, [&ordinary, &events], &inputs, None, move || {
        first_callback.send(()).unwrap();
    });
    let intervals = editor.join().unwrap();
    let mut capture = BufWriter::new(
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(env::var_os("C263_CAPTURE").unwrap())
            .unwrap(),
    );
    capture.write_all(b"MQC263\0\x01").unwrap();
    capture.write_all(ORDINARY.as_bytes()).unwrap();
    capture.write_all(EVENTS.as_bytes()).unwrap();
    for time in intervals.into_iter().flatten() {
        capture.write_all(&time.to_le_bytes()).unwrap();
    }
    write_arm(&mut capture, &quiet);
    write_arm(&mut capture, &burst);
    capture.flush().unwrap();
    capture.get_ref().sync_all().unwrap();
}
