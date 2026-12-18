use super::*;
use musicalqcompiler::public_handoff::{
    process_job::JobStatus,
    process_worker::queue::{ProcessQueue, QueueOutcome, Shutdown},
};
use std::{fs, num::NonZeroU32, path::Path};

const ISOLATED_BLOCKS: usize = 2048;
const LIMIT: Duration = Duration::from_secs(10);
const STOP_CODE: u32 = 0xc265;

struct Credit {
    start: u64,
    end: u64,
    job: JobStatus,
}

fn collect(
    origin: Instant,
    start: u64,
    queue: &mut ProcessQueue,
    expected: QueueOutcome,
    directory: &Path,
    exit_code: u32,
) -> Credit {
    let deadline = Instant::now() + LIMIT;
    let completion = loop {
        if let Some(completion) = queue.poll().unwrap() {
            break completion;
        }
        assert!(Instant::now() < deadline, "isolated queue did not drain");
        thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(completion.directory, directory);
    assert_eq!(completion.outcome, expected);
    assert_eq!(completion.job.active_processes, 0);
    assert_eq!(completion.job.root_exit_code, Some(exit_code));
    assert!(queue.poll().unwrap().is_none());
    Credit {
        start,
        end: as_ns(origin.elapsed()),
        job: completion.job,
    }
}

fn run_editor(origin: Instant, compiler: PathBuf, root: PathBuf, expected: &[u8]) -> [Credit; 3] {
    let mut queue = ProcessQueue::new(compiler, NonZeroU32::new(8).unwrap());
    let obsolete = root.join("superseded");
    queue
        .submit(SOURCE.into(), obsolete.clone(), false, LIMIT)
        .unwrap();
    let start = as_ns(origin.elapsed());
    assert!(queue.start_next().unwrap());
    for edit in 0..OVERWRITTEN_EDITS {
        queue
            .submit(
                SOURCE.into(),
                root.join(format!("edit-{edit:02}")),
                edit % 2 == 0,
                LIMIT,
            )
            .unwrap();
        assert!(!queue.start_next().unwrap());
    }
    let latest = root.join("latest");
    queue
        .submit(SOURCE.into(), latest.clone(), true, LIMIT)
        .unwrap();
    assert!(!latest.exists());
    assert!(!queue.start_next().unwrap());
    let superseded = collect(
        origin,
        start,
        &mut queue,
        QueueOutcome::Cancelled,
        &obsolete,
        STOP_CODE,
    );
    assert!(obsolete.join("source.aud").is_file());
    assert!(queue.take_ready().is_none());
    assert!((0..OVERWRITTEN_EDITS).all(|edit| !root.join(format!("edit-{edit:02}")).exists()));

    let start = as_ns(origin.elapsed());
    assert!(queue.start_next().unwrap());
    let ready = collect(origin, start, &mut queue, QueueOutcome::Ready, &latest, 0);
    let artifact = queue.take_ready().unwrap();
    assert_eq!(artifact.image_sha256(), EVENTS);
    assert_eq!(artifact.image(), expected);
    assert!(queue.take_ready().is_none());
    assert!(!queue.start_next().unwrap());

    let interrupted = root.join("shutdown");
    queue
        .submit(SOURCE.into(), interrupted.clone(), false, LIMIT)
        .unwrap();
    let start = as_ns(origin.elapsed());
    assert!(queue.start_next().unwrap());
    assert_eq!(queue.shutdown(), Shutdown::Draining);
    assert_eq!(queue.shutdown(), Shutdown::Draining);
    let refused = root.join("refused after shutdown");
    assert!(queue
        .submit(SOURCE.into(), refused.clone(), false, LIMIT)
        .is_err());
    assert!(!queue.start_next().unwrap());
    let shutdown = collect(
        origin,
        start,
        &mut queue,
        QueueOutcome::Cancelled,
        &interrupted,
        STOP_CODE,
    );
    assert_eq!(queue.shutdown_status(), Shutdown::Drained);
    assert!(queue.take_ready().is_none());
    assert!(interrupted.join("source.aud").is_file());
    assert!(!refused.exists());
    [superseded, ready, shutdown]
}

#[test]
#[ignore = "requires C267 held C241 images, compiler and bounded native admission"]
fn isolated_queue_cancels_and_shuts_down_during_paced_callbacks() {
    let directory = PathBuf::from(env::var_os("C255_HELD").unwrap());
    let ordinary_path = directory.join("staged-ordinary.dll");
    let events_path = directory.join("staged-events.dll");
    let _ordinary_hold = hold(&ordinary_path, ORDINARY).unwrap();
    let _events_hold = hold(&events_path, EVENTS).unwrap();
    let ordinary = unsafe { Module::load(&ordinary_path) }.unwrap();
    let events = unsafe { Module::load(&events_path) }.unwrap();
    let inputs = make_inputs(ISOLATED_BLOCKS);
    let origin = Instant::now();
    let (quiet, _) = run_arm(origin, [&ordinary, &events], &inputs, None, || {});

    let root = PathBuf::from(env::var_os("C267_BUILDS").unwrap());
    fs::create_dir(&root).unwrap();
    let compiler = PathBuf::from(env::var_os("C267_COMPILER").unwrap());
    let expected_events = fs::read(&events_path).unwrap();
    let (first_callback, wait_for_first) = sync_channel(0);
    let editor = thread::spawn(move || {
        wait_for_first.recv().unwrap();
        run_editor(origin, compiler, root, &expected_events)
    });
    let (editing, _) = run_arm(origin, [&ordinary, &events], &inputs, None, move || {
        first_callback.send(()).unwrap();
    });
    let credits = editor.join().unwrap();

    let mut capture = BufWriter::new(
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(env::var_os("C267_CAPTURE").unwrap())
            .unwrap(),
    );
    capture.write_all(b"MQC267\0\x01").unwrap();
    capture.write_all(ORDINARY.as_bytes()).unwrap();
    capture.write_all(EVENTS.as_bytes()).unwrap();
    for credit in credits {
        for time in [credit.start, credit.end] {
            capture.write_all(&time.to_le_bytes()).unwrap();
        }
        for word in [
            credit.job.root_exit_code.unwrap(),
            credit.job.active_processes,
            credit.job.total_processes,
        ] {
            capture.write_all(&word.to_le_bytes()).unwrap();
        }
    }
    write_arm(&mut capture, &quiet);
    write_arm(&mut capture, &editing);
    capture.flush().unwrap();
    capture.get_ref().sync_all().unwrap();
}
