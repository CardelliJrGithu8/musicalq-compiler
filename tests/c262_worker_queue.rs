#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::public_handoff::worker_queue::{BuildQueue, Completion};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{
    env, fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

const SOURCE: &str = include_str!("../docs/development/C238/mixed.aud");
const ORDINARY: &str = "24d6bed67984e149ec0c3ae1a9e4d4618dfc81f6b4da2e209b6b3b8cac14ce8e";
const EVENTS: &str = "4d866c3f8374f150df63c09f8edf00828d751c3dd871387b19014ec66f880255";

fn program() -> Program {
    musicalqlang::compile(SOURCE, None).unwrap()
}

fn await_completion(queue: &mut BuildQueue) -> Completion {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(completion) = queue.poll() {
            return completion;
        }
        assert!(Instant::now() < until, "worker did not return");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn queue_limits_workers_and_only_the_latest_edit_can_publish() {
    let root = env::var_os("C262_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::temp_dir().join(format!("musicalq-worker-queue-{}", std::process::id()))
        });
    fs::create_dir(&root).unwrap();
    let mut queue = BuildQueue::default();
    let first = queue
        .submit(program(), root.join("superseded-running"), false)
        .unwrap();
    assert!(queue.start_next().unwrap());
    let overwritten = queue
        .submit(program(), root.join("overwritten-queued"), false)
        .unwrap();
    queue
        .submit(program(), root.join("accepted-events"), true)
        .unwrap();
    assert!(!queue.cancel(&first));
    assert!(!queue.cancel(&overwritten));
    assert!(!queue.start_next().unwrap());
    assert_eq!(await_completion(&mut queue), Completion::Superseded);
    assert!(queue.take_ready().is_none());
    assert!(!root.join("overwritten-queued").exists());
    assert_eq!(
        sha256(&fs::read(root.join("superseded-running/public-llvm.dll")).unwrap()),
        ORDINARY
    );

    assert!(queue.start_next().unwrap());
    assert_eq!(await_completion(&mut queue), Completion::Ready);
    let cancelled = queue
        .submit(program(), root.join("cancelled-queued"), false)
        .unwrap();
    assert!(!queue.start_next().unwrap());
    assert!(queue.cancel(&cancelled));
    let accepted = queue.take_ready().unwrap();
    assert_eq!(accepted.image_sha256(), EVENTS);
    assert!(accepted.events());
    assert!(!queue.start_next().unwrap());
    assert!(!root.join("cancelled-queued").exists());

    let cancelled = queue
        .submit(program(), root.join("cancelled-running"), false)
        .unwrap();
    assert!(queue.start_next().unwrap());
    assert!(queue.cancel(&cancelled));
    assert!(!queue.start_next().unwrap());
    assert_eq!(await_completion(&mut queue), Completion::Superseded);
    assert!(queue.take_ready().is_none());
    assert_eq!(
        sha256(&fs::read(root.join("cancelled-running/public-llvm.dll")).unwrap()),
        ORDINARY
    );

    let occupied = root.join("accepted-events");
    queue.submit(program(), occupied.clone(), false).unwrap();
    assert!(queue.start_next().unwrap());
    let Completion::Failed(reason) = await_completion(&mut queue) else {
        panic!("existing output did not refuse");
    };
    assert!(reason.contains("accepted-events"));
    assert!(queue.take_ready().is_none());
    assert_eq!(
        fs::read(occupied.join("public-llvm.dll")).unwrap(),
        accepted.image()
    );

    queue
        .submit(program(), root.join("shutdown-running"), false)
        .unwrap();
    assert!(queue.start_next().unwrap());
    queue
        .submit(program(), root.join("shutdown-queued"), true)
        .unwrap();
    drop(queue);
    assert!(!root.join("shutdown-queued").exists());
    assert_eq!(
        sha256(&fs::read(root.join("shutdown-running/public-llvm.dll")).unwrap()),
        ORDINARY
    );
    println!("C262 exact outputs: superseded, cancelled, accepted, shutdown; queued negatives left no artifacts");
}
