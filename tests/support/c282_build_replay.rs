use super::{
    c273_retirement::{mapped, ns, wide, writer_status},
    c276_replay_worker::RetainedWorker,
    c278_mono_replay::{NEW, OLD, SWAP},
    c279_paced_replay::{dispatch, Callback, FRAMES},
    env, fs, hold, stage, OpenOptions, PathBuf, Slot, Write,
};
use musicalqcompiler::public_handoff::{
    boundary::migration::MigrationReceipt,
    committed_tape::{TapeBudget, TapeRecorder},
    process_worker::queue::{ProcessQueue, QueueOutcome},
    replay_worker::{ReplayConfig, ReplayError, ReplayHandoff, ReplayImage},
    PreparedBuild,
};
use std::{
    num::NonZeroU32,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = include_str!("../../docs/development/C278/new.aud");
const MAX_BUILD_CALLBACKS: usize = 3072;
const TARGET_CALLBACKS: usize = 32;
const BUILD_LIMIT: Duration = Duration::from_secs(8);

fn path(name: &str) -> PathBuf {
    env::var_os(name).unwrap().into()
}

struct Build {
    artifact: Box<PreparedBuild>,
    start: u64,
    end: u64,
    processes: u32,
}

fn compile(compiler: PathBuf, directory: PathBuf, origin: Instant) -> Build {
    let mut queue = ProcessQueue::new(compiler, NonZeroU32::new(8).unwrap());
    queue
        .submit(SOURCE.into(), directory.clone(), true, BUILD_LIMIT)
        .unwrap();
    assert!(queue.start_next().unwrap());
    let start = ns(origin.elapsed());
    let deadline = Instant::now() + BUILD_LIMIT + Duration::from_secs(2);
    let completion = loop {
        if let Some(completion) = queue.poll().unwrap() {
            break completion;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    };
    let end = ns(origin.elapsed());
    assert_eq!(completion.directory, directory);
    assert_eq!(completion.outcome, QueueOutcome::Ready);
    assert_eq!(completion.job.active_processes, 0);
    assert_eq!(completion.job.root_exit_code, Some(0));
    let artifact = queue.take_ready().unwrap();
    assert_eq!(artifact.image_sha256(), NEW);
    assert!(queue.take_ready().is_none());
    Build {
        artifact,
        start,
        end,
        processes: completion.job.total_processes,
    }
}

fn budget(blocks: usize) -> TapeBudget {
    TapeBudget {
        frames: FRAMES * blocks,
        blocks,
        events: 3 * blocks,
    }
}

#[test]
#[ignore = "requires one admitted native host, the exact compiler and bounded Windows Job execution"]
fn newly_published_build_replays_and_switches_during_paced_input() {
    fresh_build_replay(false);
}

#[test]
#[ignore = "requires C330 admitted images, the pinned compiler and bounded native execution"]
fn retained_worker_replays_fresh_publication_and_releases_before_retirement() {
    fresh_build_replay(true);
}

fn fresh_build_replay(retain_pair: bool) {
    let external = path("C282_OLD");
    let staged = path("C282_STAGED");
    let _external_hold = hold(&external, OLD).unwrap();
    stage(&fs::read(&external).unwrap(), &staged, OLD).unwrap();
    let old = unsafe { ReplayImage::open(&staged, OLD, 4608) }.unwrap();
    let old_name = wide(&staged);
    assert!(mapped(&old_name));
    let old_seed = old.module().instance(48000.0, FRAMES as u32).unwrap();
    let mut live = old.module().instance(48000.0, FRAMES as u32).unwrap();
    let mut recorded = TapeRecorder::new(old.module(), 0, budget(MAX_BUILD_CALLBACKS)).unwrap();
    let mut callbacks: Vec<Callback> =
        Vec::with_capacity(MAX_BUILD_CALLBACKS + 1 + TARGET_CALLBACKS);
    let build_root = path("C282_BUILDS");
    fs::create_dir(&build_root).unwrap();
    let compiler = path("C282_COMPILER");
    let origin = Instant::now() + Duration::from_millis(5);
    let (launch, first_callback) = mpsc::channel();
    let compiling = thread::spawn(move || {
        first_callback.recv().unwrap();
        compile(compiler, build_root.join("candidate"), origin)
    });
    callbacks.push(dispatch(
        &mut live,
        Slot::First,
        origin,
        0,
        Some(&mut recorded),
    ));
    launch.send(()).unwrap();
    while !compiling.is_finished() {
        let index = callbacks.len();
        assert!(
            index < MAX_BUILD_CALLBACKS,
            "the callback tape exhausted its build window"
        );
        callbacks.push(dispatch(
            &mut live,
            Slot::First,
            origin,
            index,
            Some(&mut recorded),
        ));
    }
    let Build {
        artifact,
        start,
        end,
        processes,
    } = compiling.join().unwrap();
    let overlap = callbacks
        .iter()
        .filter(|row| start <= row.entered && row.returned <= end)
        .count();
    assert!(overlap > 0 && processes > 1);
    let new_path = artifact.directory().join("public-llvm.dll");
    let new_name = wide(&new_path);
    assert!(!mapped(&new_name));
    assert_eq!(
        unsafe { ReplayImage::open_prepared(&artifact, OLD) }.err(),
        Some(ReplayError::ImageIdentity)
    );
    assert!(!mapped(&new_name));
    let admission_started = ns(origin.elapsed());
    let new = unsafe { ReplayImage::open_prepared(&artifact, NEW) }.unwrap();
    let image_admitted = ns(origin.elapsed());
    assert!(mapped(&new_name));
    let new_seed = new.module().instance(48000.0, FRAMES as u32).unwrap();
    let seed_prepared = ns(origin.elapsed());
    assert_eq!(new_seed.channels(), (1, 1));
    let mut handoff = ReplayHandoff::new(&old, &new);
    let first = callbacks.len() * FRAMES;
    let last = first + FRAMES;
    let ready = handoff
        .submit(
            recorded.seal(first as u64).unwrap(),
            &old_seed,
            &new_seed,
            &live,
            ReplayConfig {
                frame_budget: last as u64,
                sample_rate: 48000.0,
                frame_capacity: FRAMES as u32,
                parameter_mapping: &SWAP,
            },
        )
        .unwrap();
    let retained = retain_pair.then(RetainedWorker::spawn);
    let mut next = TapeRecorder::new(old.module(), first as u64, budget(1)).unwrap();
    let mut advance = || {
        callbacks.push(dispatch(
            &mut live,
            Slot::First,
            origin,
            first / FRAMES,
            Some(&mut next),
        ));
    };
    let late = if let Some(worker) = &retained {
        worker.while_owned(ready, advance).0.unwrap()
    } else {
        let worker = thread::spawn(move || ready.run());
        advance();
        worker.join().unwrap().unwrap()
    };
    assert_eq!(
        (late.frontier_frame(), late.remaining_frames()),
        (first as u64, FRAMES as u64)
    );
    let request = handoff
        .continue_from(late, next.seal(last as u64).unwrap(), &live)
        .unwrap();
    let (warm, worker_trace) = if let Some(worker) = retained {
        let warm = worker.while_owned(request, || ()).0.unwrap();
        let close_started = ns(origin.elapsed());
        let timing = worker.finish();
        let closed = ns(origin.elapsed());
        assert!(mapped(&old_name) && mapped(&new_name));
        assert_eq!(writer_status(&staged), 32);
        let [initial, continuation] = timing.requests.as_slice() else {
            panic!("the retained worker must finish exactly two requests");
        };
        assert!(initial[0] > 0 && continuation[0] == 0);
        assert_eq!((initial[2], continuation[2]), (0, 0));
        assert!(timing.shutdown_ns > 0);
        (
            warm,
            Some((
                close_started,
                closed,
                initial[0],
                initial[1],
                continuation[1],
                timing.shutdown_ns,
            )),
        )
    } else {
        (
            thread::spawn(move || request.run())
                .join()
                .unwrap()
                .unwrap(),
            None,
        )
    };
    assert_eq!(
        (warm.frontier_frame(), warm.remaining_frames()),
        (last as u64, 0)
    );
    let (mut target, mut activation) = handoff.accept(warm).unwrap();
    let warm_words = target.state_bits().to_vec();
    let (mut control, mut guard) = activation.connection().unwrap();
    control.request().unwrap();
    let slot = guard.begin_callback(last as u64, &live, &target);
    assert_eq!(slot, Slot::Second);
    assert_eq!(control.take_receipt(), Some(MigrationReceipt::Activated));
    let first_target = last / FRAMES;
    callbacks.push(dispatch(&mut target, slot, origin, first_target, None));
    assert!(guard.finish_activation().is_ok());
    assert!(mapped(&old_name) && mapped(&new_name));
    assert_eq!(writer_status(&staged), 32);
    drop(activation);
    drop(handoff);
    drop(old_seed);
    drop(live);
    let before_unload = ns(origin.elapsed());
    drop(old);
    let after_unload = ns(origin.elapsed());
    assert!(!mapped(&old_name) && mapped(&new_name));
    assert_eq!(writer_status(&staged), 0);
    for index in first_target + 1..first_target + TARGET_CALLBACKS {
        callbacks.push(dispatch(&mut target, Slot::Second, origin, index, None));
    }

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C282_CAPTURE"))
        .unwrap();
    writeln!(out, "c282-build-replay 1").unwrap();
    writeln!(
        out,
        "build {start} {end} {processes} {overlap} {}",
        artifact.image_sha256()
    )
    .unwrap();
    writeln!(out, "refused digest-before-load").unwrap();
    writeln!(out, "receipt {first} {FRAMES}").unwrap();
    writeln!(out, "receipt {last} 0").unwrap();
    writeln!(out, "switch {last} Second Activated").unwrap();
    writeln!(out, "unload {before_unload} {after_unload} 1 32 0 0 1").unwrap();
    write!(out, "warmed").unwrap();
    for word in warm_words {
        write!(out, " {word:08x}").unwrap();
    }
    writeln!(out).unwrap();
    for (index, row) in callbacks.iter().enumerate() {
        write!(
            out,
            "callback {index} {:?} {} {} {}",
            row.slot, row.due, row.entered, row.returned
        )
        .unwrap();
        for word in row.state {
            write!(out, " {word:08x}").unwrap();
        }
        for sample in row.pcm {
            write!(out, " {:08x}", sample.to_bits()).unwrap();
        }
        writeln!(out).unwrap();
    }
    out.sync_all().unwrap();
    if let Some((close_started, closed, pair_opened, initial_replay, final_replay, released)) =
        worker_trace
    {
        println!("C330 lifecycle {admission_started} {image_admitted} {seed_prepared} {close_started} {closed}");
        println!("C330 worker {pair_opened} {initial_replay} {final_replay} {released}");
    }
}
