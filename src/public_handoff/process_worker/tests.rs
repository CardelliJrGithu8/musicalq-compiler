use super::*;
use std::{env, os::windows::process::CommandExt, process::Command, thread};

const SOURCE: &str = include_str!("../../../docs/development/C238/mixed.aud");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn fixture_root() -> PathBuf {
    env::var_os("C265_OUT").unwrap().into()
}

fn fixture_args(name: &str) -> [OsString; 4] {
    [
        "--ignored".into(),
        "--exact".into(),
        format!("public_handoff::process_worker::tests::{name}").into(),
        "--test-threads=1".into(),
    ]
}

fn limit() -> NonZeroU32 {
    NonZeroU32::new(8).unwrap()
}

fn wait_for<T>(name: &str, mut observe: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(observed) = observe() {
            return observed;
        }
        assert!(start.elapsed() < Duration::from_secs(12), "missing {name}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn collect(worker: &mut ProcessWorker) -> Completion {
    let completion = wait_for("drained build completion", || worker.poll().unwrap());
    assert_eq!(completion.job.active_processes, 0);
    assert!(completion.job.root_exit_code.is_some());
    assert!(worker.poll().unwrap().is_none());
    completion
}

fn fixture(
    worker: &mut ProcessWorker,
    handoff: &mut Handoff,
    method: &str,
    directory: PathBuf,
    timeout: Duration,
    products: Option<&Path>,
) -> Ticket {
    assert!(worker.active.is_none());
    let ticket = handoff.next_ticket().unwrap();
    let staged = StagedBuild::new(SOURCE, directory, true).unwrap();
    if let Some(products) = products {
        for name in ["source.aud", "descriptor.bin", "dll"] {
            let file = format!("public-llvm.{name}");
            fs::copy(products.join(&file), staged.directory.join(file)).unwrap();
        }
    }
    let started = Instant::now();
    let job =
        ProcessJob::spawn(&env::current_exe().unwrap(), &fixture_args(method), limit()).unwrap();
    worker.active = Some(ActiveBuild {
        job,
        staged,
        ticket: ticket.clone(),
        started,
        limit: timeout,
        stop: None,
        termination_sent: false,
    });
    handoff.select_ticket(&ticket);
    ticket
}

#[test]
fn offline_request_refusals_preserve_handoff_selection() {
    let root = env::current_dir().unwrap();
    let mut handoff = Handoff::default();
    let mut worker = ProcessWorker::new(env::current_exe().unwrap(), limit());
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let pending = handoff
        .select(program, root.clone(), false)
        .unwrap()
        .ticket();
    assert!(worker
        .start(&mut handoff, SOURCE, root.clone(), false, Duration::ZERO)
        .is_err());
    assert!(worker
        .start(
            &mut handoff,
            SOURCE,
            PathBuf::from("relative"),
            false,
            Duration::MAX
        )
        .is_err());
    assert!(worker
        .start(&mut handoff, SOURCE, root.clone(), false, Duration::MAX)
        .is_err());
    let imports = worker
        .start(
            &mut handoff,
            "import \"missing.aud\" as Missing;",
            root,
            false,
            Duration::MAX,
        )
        .unwrap_err();
    assert!(imports.contains("imports require an explicit source provider"));
    assert!(worker.poll().unwrap().is_none());
    assert!(handoff.cancel(&pending));
}

#[test]
#[ignore = "bounded C265 Job leaf"]
fn c265_slow_leaf() {
    fs::write(
        fixture_root().join("leaf.pid"),
        std::process::id().to_string(),
    )
    .unwrap();
    thread::sleep(Duration::from_secs(20));
    fs::write(fixture_root().join("leaf.was_not_stopped"), b"unexpected").unwrap();
}

#[test]
#[ignore = "bounded C265 root that exits before its leaf"]
fn c265_exit_with_leaf() {
    let mut child = Command::new(env::current_exe().unwrap())
        .args(fixture_args("c265_slow_leaf"))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    // Ensure the accepted descendant has started before letting the root exit.
    wait_for("leaf start", || {
        assert!(child.try_wait().unwrap().is_none());
        fs::read_to_string(fixture_root().join("leaf.pid")).ok()
    });
}

#[test]
#[ignore = "bounded C265 successful root"]
fn c265_exit_success() {}

#[test]
#[ignore = "bounded C265 nonzero exit root"]
fn c265_exit_failure() {
    std::process::exit(23);
}

#[test]
#[ignore = "compile and process-launch controls require reviewed C265 admission"]
fn reviewed_process_worker_lifecycle() {
    let root = fixture_root();
    fs::create_dir(&root).unwrap();
    let mut handoff = Handoff::default();
    let mut worker = ProcessWorker::new(env::var_os("C265_COMPILER").unwrap().into(), limit());
    let regular_limit = Duration::from_secs(10);

    let first = root.join("real stereo event build");
    let selected = worker
        .start(&mut handoff, SOURCE, first.clone(), true, regular_limit)
        .unwrap();
    assert!(fs::write(first.join("source.aud"), b"cannot change the held input").is_err());
    let completion = collect(&mut worker);
    let Outcome::Built(build) = completion.outcome else {
        panic!("real compiler did not build")
    };
    assert_eq!(completion.job.root_exit_code, Some(0));
    assert!(completion.job.total_processes > 1);
    assert_eq!(build.directory(), first);
    assert_eq!(
        build.image(),
        fs::read(first.join("public-llvm.dll")).unwrap()
    );
    assert_eq!(build.image_sha256(), sha256(build.image()));
    assert!(build.events());
    let digest = build.image_sha256().to_string();
    let mut foreign = Handoff::default();
    let (refusal, build) = foreign.publish(build).err().unwrap();
    assert_eq!(refusal, super::super::PublishRefusal::ForeignOwner);
    assert!(handoff.publish(build).is_ok());
    assert!(!worker.cancel(&selected));
    assert_eq!(handoff.take_ready().unwrap().image_sha256(), digest);
    println!(
        "C265 real stereo event build {digest} with {} Job processes",
        completion.job.total_processes
    );

    let stopped = root.join("cancelled with output");
    let cancelled = fixture(
        &mut worker,
        &mut handoff,
        "c265_exit_with_leaf",
        stopped.clone(),
        regular_limit,
        Some(&first),
    );
    let leaf: u32 = wait_for("leaf PID", || {
        fs::read_to_string(root.join("leaf.pid"))
            .ok()
            .and_then(|id| id.parse().ok())
    });
    let pending = wait_for("root exit with a live descendant", || {
        let job = &worker.active.as_ref().unwrap().job;
        let status = job.status().unwrap();
        (status.root_exit_code == Some(0) && status.active_processes > 0).then_some(status)
    });
    assert!(worker
        .active
        .as_ref()
        .unwrap()
        .job
        .member_process_ids()
        .unwrap()
        .contains(&leaf));
    assert!(worker.poll().unwrap().is_none());
    assert!(!worker.cancel(&selected));
    assert!(worker.cancel(&cancelled));
    assert!(!worker.cancel(&cancelled));
    let next = root.join("next edit");
    assert!(worker
        .start(&mut handoff, SOURCE, next.clone(), false, regular_limit)
        .is_err());
    assert!(!next.exists());
    assert!(worker.poll().unwrap().is_none());
    let cancelled = collect(&mut worker);
    assert!(matches!(cancelled.outcome, Outcome::Cancelled));
    assert_eq!(cancelled.job.root_exit_code, Some(0));
    assert!(stopped.join("public-llvm.dll").is_file());
    assert!(!root.join("leaf.was_not_stopped").exists());
    assert!(handoff.take_ready().is_none());
    println!("C265 refused publication with {} Job members still active at root exit, including leaf {leaf}", pending.active_processes);

    // A fresh edit is admitted immediately after collection. Use the other
    // export family to distinguish the new build from the stopped payload.
    worker
        .start(&mut handoff, SOURCE, next.clone(), false, regular_limit)
        .unwrap();
    let Outcome::Built(build) = collect(&mut worker).outcome else {
        panic!("next edit did not build")
    };
    assert!(!build.events());
    assert_ne!(build.image_sha256(), digest);
    println!("C265 next ordinary edit {}", build.image_sha256());
    assert!(handoff.publish(build).is_ok());
    handoff.take_ready().unwrap();

    let late = root.join("natural root exit past observation limit");
    let race_limit = Duration::from_secs(2);
    let late_ticket = fixture(
        &mut worker,
        &mut handoff,
        "c265_exit_success",
        late.clone(),
        race_limit,
        Some(&first),
    );
    let active = worker.active.as_ref().unwrap();
    wait_for("normal full Job drain", || {
        let status = active.job.status().unwrap();
        (status.root_exit_code == Some(0) && status.active_processes == 0).then_some(())
    });
    assert!(active.started.elapsed() < race_limit);
    thread::sleep(race_limit.saturating_sub(active.started.elapsed()) + Duration::from_millis(10));
    let late = collect(&mut worker);
    assert!(matches!(late.outcome, Outcome::TimedOut));
    assert_eq!(late.job.root_exit_code, Some(0));
    assert!(!worker.cancel(&late_ticket));
    assert!(handoff.take_ready().is_none());

    let expired = root.join("real compiler expired");
    worker
        .start(
            &mut handoff,
            SOURCE,
            expired.clone(),
            true,
            Duration::from_nanos(1),
        )
        .unwrap();
    let expired_result = collect(&mut worker);
    assert!(matches!(expired_result.outcome, Outcome::TimedOut));
    assert!(expired.join("source.aud").is_file());
    println!(
        "C265 late normal exit and real timeout refused; real timeout root code {:?}",
        expired_result.job.root_exit_code
    );

    fixture(
        &mut worker,
        &mut handoff,
        "c265_exit_failure",
        root.join("compiler failed"),
        regular_limit,
        Some(&first),
    );
    assert!(matches!(
        collect(&mut worker).outcome,
        Outcome::CompilerFailed(23)
    ));

    for (suffix, value, explanation) in [
        ("source.aud", b"wrong source".as_slice(), "source differs"),
        (
            "descriptor.bin",
            b"wrong descriptor".as_slice(),
            "descriptor differs",
        ),
        ("dll", b"not a PE image".as_slice(), "public image rejected"),
    ] {
        let changed = root.join(format!("refused {suffix}"));
        fixture(
            &mut worker,
            &mut handoff,
            "c265_exit_success",
            changed.clone(),
            regular_limit,
            Some(&first),
        );
        fs::write(changed.join(format!("public-llvm.{suffix}")), value).unwrap();
        let completion = collect(&mut worker);
        assert_eq!(completion.job.root_exit_code, Some(0));
        let Outcome::ArtifactRefused(message) = completion.outcome else {
            panic!("accepted altered {suffix}")
        };
        assert!(message.contains(explanation), "{message}");
        assert!(handoff.take_ready().is_none());
        println!("C265 altered {suffix} refused: {message}");
    }
    let wrong_family = root.join("refused ordinary image against event request");
    fixture(
        &mut worker,
        &mut handoff,
        "c265_exit_success",
        wrong_family.clone(),
        regular_limit,
        Some(&first),
    );
    fs::copy(
        next.join("public-llvm.dll"),
        wrong_family.join("public-llvm.dll"),
    )
    .unwrap();
    assert!(
        matches!(collect(&mut worker).outcome, Outcome::ArtifactRefused(message) if message.contains("declared export boundary"))
    );
    assert!(handoff.take_ready().is_none());
    println!("C265 normal exit with wrong public export family refused");
}

#[test]
fn offline_queue_cancellation_and_shutdown_without_spawn() {
    use queue::{ProcessQueue, Shutdown};

    let mut queue = ProcessQueue::new(PathBuf::from("refused.exe"), limit());
    let root = env::current_dir().unwrap();
    let first = queue
        .submit(SOURCE.into(), root.clone(), true, Duration::MAX)
        .unwrap();
    let latest = queue
        .submit(SOURCE.into(), root.clone(), true, Duration::MAX)
        .unwrap();
    assert!(!queue.cancel(&first));
    assert!(queue.cancel(&latest));
    assert!(!queue.cancel(&latest));
    assert!(!queue.start_next().unwrap());
    let discarded = queue
        .submit(SOURCE.into(), root.clone(), true, Duration::MAX)
        .unwrap();
    assert_eq!(queue.shutdown_status(), Shutdown::Open);
    assert_eq!(queue.shutdown(), Shutdown::Drained);
    assert_eq!(queue.shutdown(), Shutdown::Drained);
    assert!(!queue.cancel(&discarded));
    assert!(queue
        .submit(SOURCE.into(), root, true, Duration::MAX)
        .is_err());
    assert!(!queue.start_next().unwrap());
    assert!(queue.poll().unwrap().is_none());
}

#[test]
#[ignore = "compile and process-launch controls require reviewed C266 admission"]
fn reviewed_isolated_edit_queue_and_shutdown() {
    use queue::{ProcessQueue, QueueCompletion, QueueOutcome, Shutdown};

    fn collect(
        queue: &mut ProcessQueue,
        ticket: &Ticket,
        expected: QueueOutcome,
    ) -> QueueCompletion {
        let completion = wait_for("drained queue completion", || queue.poll().unwrap());
        assert!(completion.ticket.same_request(ticket));
        assert_eq!(completion.job.active_processes, 0);
        assert!(completion.job.root_exit_code.is_some());
        assert_eq!(completion.outcome, expected);
        assert!(queue.poll().unwrap().is_none());
        completion
    }

    let root = PathBuf::from(env::var_os("C266_OUT").unwrap());
    fs::create_dir(&root).unwrap();
    let compiler = PathBuf::from(env::var_os("C266_COMPILER").unwrap());
    let mut queue = ProcessQueue::new(compiler.clone(), limit());
    let regular = Duration::from_secs(10);
    let refused = root.join("occupied output");
    fs::create_dir(&refused).unwrap();
    fs::write(refused.join("sentinel"), b"owner").unwrap();
    queue
        .submit(SOURCE.into(), refused.clone(), true, regular)
        .unwrap();
    assert!(queue.start_next().is_err());
    assert!(!queue.start_next().unwrap());
    assert_eq!(fs::read(refused.join("sentinel")).unwrap(), b"owner");

    let superseded = root.join("superseded active");
    let old = queue
        .submit(SOURCE.into(), superseded.clone(), true, regular)
        .unwrap();
    assert!(queue.start_next().unwrap());
    let mut overwritten = Vec::new();
    for index in 0..24 {
        let path = root.join(format!("overwritten-{index:02}"));
        let ticket = queue
            .submit(SOURCE.into(), path.clone(), index % 2 == 0, regular)
            .unwrap();
        overwritten.push((ticket, path));
    }
    let ordinary = root.join("accepted ordinary");
    let latest = queue
        .submit(SOURCE.into(), ordinary.clone(), false, regular)
        .unwrap();
    assert!(!queue.start_next().unwrap());
    assert!(!ordinary.exists());
    for (ticket, path) in &overwritten {
        assert!(!queue.cancel(ticket));
        assert!(!path.exists());
    }
    let stopped = collect(&mut queue, &old, QueueOutcome::Cancelled);
    assert_eq!(stopped.directory, superseded);
    assert!(superseded.join("source.aud").is_file());
    assert!(queue.take_ready().is_none());
    assert!(queue.start_next().unwrap());
    let completed = collect(&mut queue, &latest, QueueOutcome::Ready);
    assert_eq!(completed.directory, ordinary);

    let cancelled_pending = root.join("cancelled pending");
    let pending = queue
        .submit(SOURCE.into(), cancelled_pending.clone(), true, regular)
        .unwrap();
    assert!(!queue.start_next().unwrap());
    assert!(queue.cancel(&pending));
    assert!(!cancelled_pending.exists());
    assert!(!queue.cancel(&latest));
    let ordinary = queue.take_ready().unwrap();
    assert!(!ordinary.events());
    println!(
        "C266 24 overwritten edits and a cancelled pending edit left no directories; ordinary {}",
        ordinary.image_sha256()
    );
    assert!(!queue.start_next().unwrap());

    let cancelled_path = root.join("cancelled running");
    let running = queue
        .submit(SOURCE.into(), cancelled_path.clone(), true, regular)
        .unwrap();
    assert!(queue.start_next().unwrap());
    let mut foreign = ProcessQueue::new(compiler, limit());
    let foreign_ticket = foreign
        .submit(SOURCE.into(), root.join("foreign"), false, regular)
        .unwrap();
    assert!(!queue.cancel(&foreign_ticket));
    assert!(queue.cancel(&running));
    assert!(!queue.cancel(&running));
    let events = root.join("accepted events");
    let recovered = queue
        .submit(SOURCE.into(), events.clone(), true, regular)
        .unwrap();
    assert!(!queue.start_next().unwrap());
    assert!(!events.exists());
    let cancel = collect(&mut queue, &running, QueueOutcome::Cancelled);
    assert!(cancelled_path.join("source.aud").is_file());
    assert!(queue.start_next().unwrap());
    collect(&mut queue, &recovered, QueueOutcome::Ready);
    let artifact = queue.take_ready().unwrap();
    assert!(artifact.events());
    assert_ne!(artifact.image_sha256(), ordinary.image_sha256());
    println!(
        "C266 explicit cancellation root {:?}, recovered event image {}",
        cancel.job.root_exit_code,
        artifact.image_sha256()
    );

    let timeout_dir = root.join("timed out");
    let timed_out = queue
        .submit(
            SOURCE.into(),
            timeout_dir.clone(),
            true,
            Duration::from_nanos(1),
        )
        .unwrap();
    assert!(queue.start_next().unwrap());
    collect(&mut queue, &timed_out, QueueOutcome::TimedOut);
    assert!(timeout_dir.join("source.aud").is_file());
    assert!(queue.take_ready().is_none());

    let active_dir = root.join("shutdown active");
    let active = queue
        .submit(SOURCE.into(), active_dir.clone(), true, regular)
        .unwrap();
    assert!(queue.start_next().unwrap());
    let discarded = root.join("shutdown pending");
    let queued = queue
        .submit(SOURCE.into(), discarded.clone(), false, regular)
        .unwrap();
    assert_eq!(queue.shutdown(), Shutdown::Draining);
    assert_eq!(queue.shutdown(), Shutdown::Draining);
    let after = root.join("after shutdown");
    assert!(queue
        .submit(SOURCE.into(), after.clone(), true, regular)
        .is_err());
    assert!(!queue.cancel(&queued));
    assert!(!queue.start_next().unwrap());
    let closed = collect(&mut queue, &active, QueueOutcome::Cancelled);
    assert_eq!(queue.shutdown_status(), Shutdown::Drained);
    assert_eq!(queue.shutdown(), Shutdown::Drained);
    assert!(queue.take_ready().is_none());
    assert!(active_dir.join("source.aud").is_file());
    assert!(!discarded.exists() && !after.exists());
    println!(
        "C266 shutdown cancelled the owned Job with root {:?} and discarded the pending edit",
        closed.job.root_exit_code
    );

    let retained = root.join("accepted before shutdown");
    let accepted = foreign
        .submit(SOURCE.into(), retained, false, regular)
        .unwrap();
    assert!(foreign.start_next().unwrap());
    collect(&mut foreign, &accepted, QueueOutcome::Ready);
    assert_eq!(foreign.shutdown(), Shutdown::Drained);
    assert_eq!(
        foreign.take_ready().unwrap().image_sha256(),
        ordinary.image_sha256()
    );
    assert!(foreign.take_ready().is_none());
    println!("C266 drained shutdown preserved the accepted artifact until it was taken");
}
