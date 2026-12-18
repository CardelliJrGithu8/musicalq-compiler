use super::{
    c270_migration_boundary::{
        dispatch, prepared, read_state, samples, NEW, NEW_CHECKPOINT, OLD, OLD_CHECKPOINT,
    },
    c273_retirement::writer_status,
    c274_catch_up::words,
    env, fs, stage, Event, Instance, Module, OpenOptions, PathBuf, Slot, Write,
};
use musicalqcompiler::public_handoff::{
    boundary::migration::MigrationReceipt,
    catch_up::{CatchUpError, ParameterMapping, ReplayBlock, ReplayOwner},
    committed_tape::{CommittedTape, TapeBudget, TapeRecorder},
    replay_worker::{
        ReplayConfig, ReplayError, ReplayHandoff, ReplayImage, ReplayReceipt, ReplayRequest,
    },
};
use std::{path::Path, sync::mpsc, thread, time::Instant};

fn path(variable: &str) -> PathBuf {
    env::var_os(variable).unwrap().into()
}

fn captured<'image>(module: &'image Module, seed: &[u32]) -> Capture<'image> {
    let mut live = module.instance(48000.0, 64).unwrap();
    let mut prefix = [0.0; 7];
    dispatch(&mut live, &mut prefix);
    assert_eq!(live.state_bits(), seed);
    let mut recorder = TapeRecorder::new(
        module,
        7,
        TapeBudget {
            frames: 5,
            blocks: 2,
            events: 6,
        },
    )
    .unwrap();
    let mut gap = [0.0; 5];
    for (start, count, data) in [
        (0, 2, [(0, 0.5), (0, 2.0), (1, 1.5)]),
        (2, 3, [(1, 0.25), (2, 0.125), (2, 0.5)]),
    ] {
        let mut events = data.map(|(offset, value)| Event {
            offset,
            index: 0,
            value,
        });
        let status = live.process_events(None, &mut gap[start..start + count], &events);
        assert_eq!(status, 0);
        recorder
            .record_after_callback(
                &live,
                status,
                ReplayBlock {
                    start_frame: 7 + start as u64,
                    frames: count,
                    input: None,
                    events: &events,
                },
            )
            .unwrap();
        events.fill(Event::default());
    }
    Capture {
        tape: recorder.seal(12).unwrap(),
        live,
        prefix,
        gap,
    }
}

struct Capture<'image> {
    tape: CommittedTape<'image>,
    live: Instance<'image>,
    prefix: [f32; 7],
    gap: [f32; 5],
}

fn config(frame_budget: u64) -> ReplayConfig<'static> {
    ReplayConfig {
        frame_budget,
        sample_rate: 48000.0,
        frame_capacity: 64,
        parameter_mapping: &[ParameterMapping {
            source: 0,
            target: 0,
        }],
    }
}

#[test]
#[ignore = "requires C276 exact images, canonical checkpoints and bounded native admission"]
fn worker_tape_is_request_bound_and_activation_is_frontier_bound() {
    let old_path = path("C276_OLD");
    let new_path = path("C276_NEW");
    assert_eq!(
        unsafe { ReplayImage::open(&old_path, NEW, 4608) }.err(),
        Some(ReplayError::ImageIdentity)
    );
    let old = unsafe { ReplayImage::open(&old_path, OLD, 4608) }.unwrap();
    let new = unsafe { ReplayImage::open(&new_path, NEW, 4608) }.unwrap();
    let peer = unsafe { ReplayImage::open(&old_path, OLD, 4608) }.unwrap();
    let old_words = read_state(&path("C276_LIVE_CHECKPOINT"), OLD_CHECKPOINT, 14);
    let new_words = read_state(&path("C276_MIGRATED_CHECKPOINT"), NEW_CHECKPOINT, 16);
    let old_seed = prepared(old.module(), &old_words);
    let new_seed = prepared(new.module(), &new_words);
    let mut handoff = ReplayHandoff::new(&old, &new);
    let mut other = ReplayHandoff::new(&old, &new);
    let capture = || captured(old.module(), &old_words);
    let submit = |handoff: &mut ReplayHandoff<'_, '_>, data: Capture<'_>| {
        handoff
            .submit(data.tape, &old_seed, &new_seed, &data.live, config(5))
            .unwrap()
    };

    let peer_data = captured(peer.module(), &old_words);
    assert_eq!(
        handoff
            .submit(
                peer_data.tape,
                &old_seed,
                &new_seed,
                &peer_data.live,
                config(5)
            )
            .err(),
        Some(ReplayError::OwnerMismatch(ReplayOwner::Source))
    );
    let too_long = capture();
    let rejected = handoff
        .submit(
            too_long.tape,
            &old_seed,
            &new_seed,
            &too_long.live,
            config(4),
        )
        .unwrap();
    let rejected_ticket = rejected.ticket();
    assert_eq!(
        thread::spawn(move || rejected.run()).join().unwrap().err(),
        Some(ReplayError::Replay(CatchUpError::FrameBudget))
    );
    assert!(handoff.cancel(&rejected_ticket));

    let stale = submit(&mut handoff, capture());
    let stale_ticket = stale.ticket();
    let blocked = capture();
    assert_eq!(
        handoff
            .submit(blocked.tape, &old_seed, &new_seed, &blocked.live, config(5))
            .err(),
        Some(ReplayError::AlreadySelected)
    );
    let (owned, wait_owned) = mpsc::channel();
    let (resume, wait_resume) = mpsc::channel();
    let worker = thread::spawn(move || {
        owned.send(thread::current().id()).unwrap();
        wait_resume.recv().unwrap();
        stale.run().unwrap()
    });
    assert_ne!(wait_owned.recv().unwrap(), thread::current().id());
    assert!(handoff.cancel(&stale_ticket));
    let Capture {
        tape,
        live,
        prefix,
        gap,
    } = capture();
    let active = handoff
        .submit(tape, &old_seed, &new_seed, &live, config(5))
        .unwrap();
    let active_ticket = active.ticket();
    let identical = submit(&mut other, capture());
    let identical_ticket = identical.ticket();
    assert!(!other.cancel(&active_ticket));
    resume.send(()).unwrap();
    let stale_receipt = worker.join().unwrap();
    assert_eq!(
        handoff.accept(stale_receipt).err().unwrap().0,
        ReplayError::NoLongerSelected
    );

    let active_receipt = thread::spawn(move || active.run()).join().unwrap().unwrap();
    let (foreign, returned) = other.accept(active_receipt).err().unwrap();
    assert_eq!(foreign, ReplayError::ForeignOwner);
    assert!(other.cancel(&identical_ticket));
    drop(identical);
    let (mut target, mut activation) = handoff.accept(returned).unwrap();
    let target_words = target.state_bits().to_vec();
    let frontier = live.state_bits().to_vec();
    let (mut control, mut guard) = activation.connection().unwrap();
    control.request().unwrap();
    let selected = guard.begin_callback(12, &live, &target);
    let switched = control.take_receipt().unwrap();
    assert_eq!(
        (selected, switched),
        (Slot::Second, MigrationReceipt::Activated)
    );
    let mut suffix = [0.0; 4];
    dispatch(&mut target, &mut suffix);
    assert_eq!(live.state_bits(), frontier);
    assert!(guard.finish_activation().is_ok());
    assert!(activation.connection().is_none());
    drop(activation);
    assert!(!handoff.cancel(&active_ticket));

    let late = capture();
    let pending = handoff
        .submit(late.tape, &old_seed, &new_seed, &late.live, config(5))
        .unwrap();
    let work = thread::spawn(move || pending.run());
    let mut late_live = late.live;
    let mut old_suffix = [0.0; 2];
    dispatch(&mut late_live, &mut old_suffix[..1]);
    let (late_target, mut late_activation) = handoff.accept(work.join().unwrap().unwrap()).unwrap();
    let (mut control, mut guard) = late_activation.connection().unwrap();
    control.request().unwrap();
    let late_slot = guard.begin_callback(13, &late_live, &late_target);
    let late_receipt = control.take_receipt().unwrap();
    assert_eq!(
        (late_slot, late_receipt),
        (Slot::First, MigrationReceipt::AnchorMismatch)
    );
    assert_eq!(late_target.state_bits(), target_words);
    dispatch(&mut late_live, &mut old_suffix[1..]);

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C276_CAPTURE"))
        .unwrap();
    writeln!(out, "c276-replay-worker 1").unwrap();
    writeln!(out, "selected {selected:?} {switched:?}").unwrap();
    writeln!(out, "late {late_slot:?} {late_receipt:?}").unwrap();
    writeln!(out, "refused image owner budget busy stale foreign").unwrap();
    samples(&mut out, "prefix", &prefix);
    samples(&mut out, "gap", &gap);
    words(&mut out, "source", &frontier);
    words(&mut out, "candidate", &target_words);
    samples(&mut out, "suffix", &suffix);
    samples(&mut out, "old-suffix", &old_suffix);
    words(&mut out, "old-after", late_live.state_bits());
    out.sync_all().unwrap();
}

fn record_next<'image>(
    module: &'image Module,
    live: &mut Instance<'_>,
    start_frame: u64,
    output: &mut [f32],
    events: &[Event],
) -> CommittedTape<'image> {
    let mut recorder = TapeRecorder::new(
        module,
        start_frame,
        TapeBudget {
            frames: output.len(),
            blocks: 1,
            events: events.len(),
        },
    )
    .unwrap();
    let status = live.process_events(None, output, events);
    assert_eq!(status, 0);
    recorder
        .record_after_callback(
            live,
            status,
            ReplayBlock {
                start_frame,
                frames: output.len(),
                input: None,
                events,
            },
        )
        .unwrap();
    recorder.seal(start_frame + output.len() as u64).unwrap()
}

struct Work {
    request: ReplayRequest,
    started: mpsc::Sender<()>,
    proceed: mpsc::Receiver<()>,
    result: mpsc::Sender<Result<ReplayReceipt, ReplayError>>,
}

pub(super) struct RetainedWorker {
    input: mpsc::Sender<Work>,
    thread: thread::JoinHandle<Timing>,
}

#[derive(Default)]
pub(super) struct Timing {
    // Pair open, replay and pair release for each request.
    pub(super) requests: Vec<[u128; 3]>,
    pub(super) shutdown_ns: u128,
}

impl RetainedWorker {
    pub(super) fn spawn() -> Self {
        Self::with_reuse(true)
    }

    fn with_reuse(reuse: bool) -> Self {
        let (input, output) = mpsc::channel::<Work>();
        let thread = thread::spawn(move || {
            let mut images = None;
            let mut timing = Timing::default();
            while let Ok(work) = output.recv() {
                work.started.send(()).unwrap();
                work.proceed.recv().unwrap();
                let mut stages = [0; 3];
                let result = (|| {
                    if images.is_none() {
                        let start = Instant::now();
                        images = Some(work.request.open_worker()?);
                        stages[0] = start.elapsed().as_nanos();
                    }
                    let start = Instant::now();
                    let replayed = images.as_ref().unwrap().run(work.request);
                    stages[1] = start.elapsed().as_nanos();
                    replayed
                })();
                if !reuse {
                    let start = Instant::now();
                    drop(images.take());
                    stages[2] = start.elapsed().as_nanos();
                }
                timing.requests.push(stages);
                work.result.send(result).unwrap();
            }
            if images.is_some() {
                let start = Instant::now();
                drop(images);
                timing.shutdown_ns = start.elapsed().as_nanos();
            }
            timing
        });
        Self { input, thread }
    }

    pub(super) fn while_owned<R>(
        &self,
        request: ReplayRequest,
        advance: impl FnOnce() -> R,
    ) -> (Result<ReplayReceipt, ReplayError>, R) {
        let (signal, started) = mpsc::channel();
        let (resume, proceed) = mpsc::channel();
        let (result, received) = mpsc::channel();
        self.input
            .send(Work {
                request,
                started: signal,
                proceed,
                result,
            })
            .ok()
            .unwrap();
        started.recv().unwrap();
        let next = advance();
        resume.send(()).unwrap();
        (received.recv().unwrap(), next)
    }

    pub(super) fn finish(self) -> Timing {
        drop(self.input);
        self.thread.join().unwrap()
    }
}

fn while_worker_owns<R>(
    worker: Option<&RetainedWorker>,
    request: ReplayRequest,
    advance: impl FnOnce() -> R,
) -> (ReplayReceipt, R) {
    if let Some(worker) = worker {
        let (result, next) = worker.while_owned(request, advance);
        return (result.unwrap(), next);
    }
    let (owned, started) = mpsc::channel();
    let (resume, proceed) = mpsc::channel();
    let worker = thread::spawn(move || {
        owned.send(()).unwrap();
        proceed.recv().unwrap();
        request.run().unwrap()
    });
    started.recv().unwrap();
    let next = advance();
    resume.send(()).unwrap();
    (worker.join().unwrap(), next)
}

#[test]
#[ignore = "requires C277 exact images, canonical checkpoints and bounded native admission"]
fn two_continuations_reach_the_live_frontier_with_one_shared_budget() {
    let old = unsafe { ReplayImage::open(&path("C276_OLD"), OLD, 4608) }.unwrap();
    let new = unsafe { ReplayImage::open(&path("C276_NEW"), NEW, 4608) }.unwrap();
    continuation_trace(&old, &new, &path("C277_CAPTURE"), None);
}

fn continuation_trace(
    old: &ReplayImage,
    new: &ReplayImage,
    trace: &Path,
    worker: Option<&RetainedWorker>,
) {
    let old_words = read_state(&path("C276_LIVE_CHECKPOINT"), OLD_CHECKPOINT, 14);
    let new_words = read_state(&path("C276_MIGRATED_CHECKPOINT"), NEW_CHECKPOINT, 16);
    let old_seed = prepared(old.module(), &old_words);
    let new_seed = prepared(new.module(), &new_words);
    let Capture {
        tape,
        mut live,
        prefix,
        gap,
    } = captured(old.module(), &old_words);
    let mut handoff = ReplayHandoff::new(&old, &new);
    let initial = handoff
        .submit(tape, &old_seed, &new_seed, &live, config(8))
        .unwrap();
    let initial_ticket = initial.ticket();
    let event = |offset, value| Event {
        offset,
        index: 0,
        value,
    };
    let mut delta_one = [0.0; 1];
    let (first, next_tape) = while_worker_owns(worker, initial, || {
        record_next(
            old.module(),
            &mut live,
            12,
            &mut delta_one,
            &[event(0, 1.0), event(0, 0.25)],
        )
    });
    let first_marks = (first.frontier_frame(), first.remaining_frames());
    assert_eq!(first_marks, (12, 3));

    let wrong_start = captured(old.module(), &old_words).tape;
    let (position, first) = handoff
        .continue_from(first, wrong_start, &live)
        .err()
        .unwrap();
    assert_eq!(position, ReplayError::ContinuationPosition);
    let empty = TapeRecorder::new(
        old.module(),
        12,
        TapeBudget {
            frames: 0,
            blocks: 0,
            events: 0,
        },
    )
    .unwrap()
    .seal(12)
    .unwrap();
    let (empty, first) = handoff.continue_from(first, empty, &live).err().unwrap();
    assert_eq!(empty, ReplayError::ContinuationPosition);

    let continued = handoff.continue_from(first, next_tape, &live).unwrap();
    let continued_ticket = continued.ticket();
    assert!(!handoff.cancel(&initial_ticket));
    let mut delta_two = [0.0; 2];
    let (second, next_tape) = while_worker_owns(worker, continued, || {
        record_next(
            old.module(),
            &mut live,
            13,
            &mut delta_two,
            &[event(0, 0.5), event(1, 1.0), event(1, 2.0)],
        )
    });
    let second_marks = (second.frontier_frame(), second.remaining_frames());
    assert_eq!(second_marks, (13, 2));
    let final_work = handoff.continue_from(second, next_tape, &live).unwrap();
    assert!(!handoff.cancel(&continued_ticket));
    let (final_receipt, ()) = while_worker_owns(worker, final_work, || ());
    let final_marks = (
        final_receipt.frontier_frame(),
        final_receipt.remaining_frames(),
    );
    assert_eq!(final_marks, (15, 0));
    let mut probe = prepared(old.module(), live.state_bits());
    let extra = record_next(old.module(), &mut probe, 15, &mut [0.0], &[]);
    let (budget, final_receipt) = handoff
        .continue_from(final_receipt, extra, &probe)
        .err()
        .unwrap();
    assert_eq!(budget, ReplayError::ContinuationBudget);

    let (mut target, mut activation) = handoff.accept(final_receipt).unwrap();
    let before_switch = live.state_bits().to_vec();
    let target_words = target.state_bits().to_vec();
    let (mut control, mut guard) = activation.connection().unwrap();
    control.request().unwrap();
    let selected = guard.begin_callback(15, &live, &target);
    let switched = control.take_receipt().unwrap();
    assert_eq!(
        (selected, switched),
        (Slot::Second, MigrationReceipt::Activated)
    );
    let mut suffix = [0.0; 4];
    dispatch(&mut target, &mut suffix);
    assert_eq!(live.state_bits(), before_switch);
    assert!(guard.finish_activation().is_ok());

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(trace)
        .unwrap();
    writeln!(out, "c277-repeated-replay 1").unwrap();
    for (frame, remaining) in [first_marks, second_marks, final_marks] {
        writeln!(out, "receipt {frame} {remaining}").unwrap();
    }
    writeln!(out, "refused {position:?} {empty:?} {budget:?}").unwrap();
    writeln!(out, "selected {selected:?} {switched:?}").unwrap();
    samples(&mut out, "prefix", &prefix);
    samples(&mut out, "gap", &gap);
    samples(&mut out, "delta-one", &delta_one);
    samples(&mut out, "delta-two", &delta_two);
    words(&mut out, "source", &before_switch);
    words(&mut out, "candidate", &target_words);
    samples(&mut out, "suffix", &suffix);
    out.sync_all().unwrap();
}

#[test]
#[ignore = "requires the C277 admitted pair and bounded worker replay"]
fn retained_exact_pair_matches_one_shot_replay() {
    let output = path("C328_OUTPUT");
    fs::create_dir(&output).unwrap();
    let one_shot = output.join("one-shot.capture");
    let retained = output.join("retained.capture");
    let after_refusals = output.join("after-refusals.capture");
    let source_path = output.join("source.dll");
    let target_path = output.join("target.dll");
    let foreign_source_path = output.join("foreign-source.dll");
    let foreign_target_path = output.join("foreign-target.dll");
    let source_bytes = fs::read(path("C276_OLD")).unwrap();
    let target_bytes = fs::read(path("C276_NEW")).unwrap();
    for file in [&source_path, &foreign_source_path] {
        stage(&source_bytes, file, OLD).unwrap();
    }
    for file in [&target_path, &foreign_target_path] {
        stage(&target_bytes, file, NEW).unwrap();
    }
    let worker = RetainedWorker::spawn();
    {
        let old = unsafe { ReplayImage::open(&source_path, OLD, 4608) }.unwrap();
        let new = unsafe { ReplayImage::open(&target_path, NEW, 4608) }.unwrap();
        continuation_trace(&old, &new, &one_shot, None);
        continuation_trace(&old, &new, &retained, Some(&worker));
        let foreign_old = unsafe { ReplayImage::open(&foreign_source_path, OLD, 4608) }.unwrap();
        let foreign_new = unsafe { ReplayImage::open(&foreign_target_path, NEW, 4608) }.unwrap();
        for (source, target, role) in [
            (&foreign_old, &new, ReplayOwner::Source),
            (&old, &foreign_new, ReplayOwner::Target),
        ] {
            let source_words = read_state(&path("C276_LIVE_CHECKPOINT"), OLD_CHECKPOINT, 14);
            let target_words = read_state(&path("C276_MIGRATED_CHECKPOINT"), NEW_CHECKPOINT, 16);
            let source_seed = prepared(source.module(), &source_words);
            let target_seed = prepared(target.module(), &target_words);
            let capture = captured(source.module(), &source_words);
            let mut handoff = ReplayHandoff::new(source, target);
            let request = handoff
                .submit(
                    capture.tape,
                    &source_seed,
                    &target_seed,
                    &capture.live,
                    config(8),
                )
                .unwrap();
            let (result, ()) = worker.while_owned(request, || ());
            assert_eq!(result.err(), Some(ReplayError::OwnerMismatch(role)));
            println!("C328 foreign {role:?} refused");
        }
        continuation_trace(&old, &new, &after_refusals, Some(&worker));
    }
    let expected = fs::read(one_shot).unwrap();
    assert_eq!(expected, fs::read(retained).unwrap());
    assert_eq!(expected, fs::read(after_refusals).unwrap());
    assert_eq!(writer_status(&source_path), 32);
    assert_eq!(writer_status(&target_path), 32);
    worker.finish();
    assert_eq!(writer_status(&source_path), 0);
    assert_eq!(writer_status(&target_path), 0);
    println!("C328 held files remain protected through worker shutdown");
}

#[test]
#[ignore = "requires exact C277 images and the bounded C329 timing plan"]
fn measure_retained_pair_against_matched_one_shot() {
    let output = path("C329_OUTPUT");
    let trial: usize = env::var("C329_TRIAL").unwrap().parse().unwrap();
    assert!(trial < 3);
    fs::create_dir(&output).unwrap();
    let old = unsafe { ReplayImage::open(&path("C276_OLD"), OLD, 4608) }.unwrap();
    let new = unsafe { ReplayImage::open(&path("C276_NEW"), NEW, 4608) }.unwrap();
    let expected = fs::read(path("C329_REFERENCE")).unwrap();
    for round in 0..24 {
        let control = (round + trial) % 2 == 0;
        let second_arm_first = (round / 2 + trial) % 2 == 1;
        let mode = if control { "control" } else { "reuse" };
        for slot in 0..2 {
            let arm = if second_arm_first { 1 - slot } else { slot };
            let reuse = arm == 1 && !control;
            let worker = RetainedWorker::with_reuse(reuse);
            let trace = output.join(format!("round-{round:02}-arm-{arm}.capture"));
            continuation_trace(&old, &new, &trace, Some(&worker));
            let timing = worker.finish();
            assert_eq!(timing.requests.len(), 3);
            assert_eq!(fs::read(trace).unwrap(), expected);
            for (request, stages) in timing.requests.iter().enumerate() {
                println!(
                    "C329 request {trial} {round} {mode} {slot} {arm} {request} {} {} {}",
                    stages[0], stages[1], stages[2]
                );
            }
            println!(
                "C329 shutdown {trial} {round} {mode} {slot} {arm} {}",
                timing.shutdown_ns
            );
        }
    }
}
