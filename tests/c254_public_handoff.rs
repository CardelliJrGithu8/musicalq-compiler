#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::public_handoff::{Handoff, PreparedBuild, PublishRefusal};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{env, fs, path::PathBuf, sync::mpsc, thread};

const MIXED: &str = include_str!("../docs/development/C238/mixed.aud");
const ALTERNATE: &str = include_str!("../docs/development/C231/alternate.aud");
const MIXED_DESCRIPTOR: &str = "4852f319cee3d56a2aae2e20e4e963d1fc7f094da407ecb432bf64c83d6791ef";
const ALTERNATE_DESCRIPTOR: &str =
    "a87e63359268bb56eb4b670a513d5c8a7c8f1e1651f96ca05147eba8cae614be";

fn program(source: &str) -> Program {
    musicalqlang::compile(source, None).unwrap()
}

fn assert_artifact(build: &PreparedBuild, name: &str, events: bool, image: &str, descriptor: &str) {
    assert_eq!(build.directory().file_name().unwrap(), name);
    assert_eq!(build.events(), events);
    assert_eq!(build.image_sha256(), image);
    assert_eq!(sha256(build.image()), image);
    assert_eq!(sha256(build.descriptor()), descriptor);
    assert_eq!(
        fs::read(build.directory().join("public-llvm.dll")).unwrap(),
        build.image()
    );
    assert_eq!(
        fs::read(build.directory().join("public-llvm.descriptor.bin")).unwrap(),
        build.descriptor()
    );
    println!("{name} {image} {descriptor}");
}

#[test]
fn only_selected_worker_can_fill_the_control_side_slot() {
    let root = env::var_os("C254_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::temp_dir().join(format!("musicalq-handoff-{}", std::process::id()))
        });
    fs::create_dir(&root).unwrap();
    let mut handoff = Handoff::default();
    let mut foreign = Handoff::default();
    let older = handoff
        .select(program(MIXED), root.join("older"), false)
        .unwrap();
    let older_ticket = older.ticket();
    let (release_older, wait_older) = mpsc::channel();
    let worker = thread::spawn(move || {
        wait_older.recv().unwrap();
        older.build().unwrap()
    });
    let selected = handoff
        .select(program(ALTERNATE), root.join("selected"), true)
        .unwrap();
    let selected_ticket = selected.ticket();
    assert!(!handoff.cancel(&older_ticket));
    assert!(!foreign.cancel(&selected_ticket));
    let prepared = thread::spawn(move || selected.build().unwrap())
        .join()
        .unwrap();
    assert_artifact(
        &prepared,
        "selected",
        true,
        "2a81ffe81c21865052a17e583b3507bc9ef68c3e2edba76f8200f558e9299923",
        ALTERNATE_DESCRIPTOR,
    );
    let (reason, prepared) = foreign.publish(prepared).err().unwrap();
    assert_eq!(reason, PublishRefusal::ForeignOwner);
    assert!(foreign.take_ready().is_none());
    assert!(handoff.publish(prepared).is_ok());
    assert!(!handoff.cancel(&selected_ticket));

    release_older.send(()).unwrap();
    let (reason, rejected) = handoff.publish(worker.join().unwrap()).err().unwrap();
    assert_eq!(reason, PublishRefusal::NoLongerSelected);
    assert_artifact(
        &rejected,
        "older",
        false,
        "24d6bed67984e149ec0c3ae1a9e4d4618dfc81f6b4da2e209b6b3b8cac14ce8e",
        MIXED_DESCRIPTOR,
    );

    let cancelled = handoff
        .select(program(MIXED), root.join("cancelled"), true)
        .unwrap();
    let ticket = cancelled.ticket();
    let worker = thread::spawn(move || cancelled.build().unwrap());
    assert!(handoff.cancel(&ticket));
    assert!(!handoff.cancel(&ticket));
    let (reason, rejected) = handoff.publish(worker.join().unwrap()).err().unwrap();
    assert_eq!(reason, PublishRefusal::NoLongerSelected);
    assert_artifact(
        &rejected,
        "cancelled",
        true,
        "4d866c3f8374f150df63c09f8edf00828d751c3dd871387b19014ec66f880255",
        MIXED_DESCRIPTOR,
    );

    let next = handoff
        .select(program(ALTERNATE), root.join("next"), false)
        .unwrap();
    let (reason, waiting) = handoff
        .publish(thread::spawn(move || next.build().unwrap()).join().unwrap())
        .err()
        .unwrap();
    assert_eq!(reason, PublishRefusal::ReadySlotFull);
    let accepted = handoff.take_ready().unwrap();
    assert_eq!(
        accepted.image_sha256(),
        "2a81ffe81c21865052a17e583b3507bc9ef68c3e2edba76f8200f558e9299923"
    );
    assert!(handoff.publish(waiting).is_ok());
    let accepted = handoff.take_ready().unwrap();
    assert_artifact(
        &accepted,
        "next",
        false,
        "9a9487186d549eda35a62430094a4e9adda00f97d97b0369e99534e3ed67d530",
        ALTERNATE_DESCRIPTOR,
    );
    assert!(handoff.take_ready().is_none());

    let existing = handoff
        .select(program(MIXED), root.join("next"), true)
        .unwrap();
    let ticket = existing.ticket();
    assert!(existing.build().is_err());
    assert!(handoff.cancel(&ticket));
    assert!(handoff.take_ready().is_none());
    assert_eq!(
        sha256(&fs::read(root.join("next/public-llvm.dll")).unwrap()),
        accepted.image_sha256()
    );
}
