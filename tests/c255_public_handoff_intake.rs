#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::public_handoff::boundary::{connection, Receipt, RequestError, Slot};
use musicalqcompiler::public_handoff::{Handoff, PreparedBuild};
use musicalqlang::{
    host::{CheckpointError, Event, Instance, InstanceCheckpoint, Module},
    table_resource::sha256,
};
use std::{
    env,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};

#[path = "support/c261_handoff_stress.rs"]
mod c261_handoff_stress;

#[path = "support/c270_migration_boundary.rs"]
mod c270_migration_boundary;

#[path = "support/c271_snapshot_boundary.rs"]
mod c271_snapshot_boundary;

#[path = "support/c272_live_activation.rs"]
mod c272_live_activation;

#[path = "support/c273_retirement.rs"]
mod c273_retirement;

#[path = "support/c274_catch_up.rs"]
mod c274_catch_up;

#[path = "support/c275_committed_tape.rs"]
mod c275_committed_tape;

#[path = "support/c276_replay_worker.rs"]
mod c276_replay_worker;

#[path = "support/c278_mono_replay.rs"]
mod c278_mono_replay;

#[path = "support/c279_paced_replay.rs"]
mod c279_paced_replay;

#[path = "support/c280_stereo_tape.rs"]
mod c280_stereo_tape;

#[path = "support/c281_stereo_worker.rs"]
mod c281_stereo_worker;

#[path = "support/c282_build_replay.rs"]
mod c282_build_replay;

const SOURCE: &str = include_str!("../docs/development/C238/mixed.aud");
const ORDINARY: &str = "24d6bed67984e149ec0c3ae1a9e4d4618dfc81f6b4da2e209b6b3b8cac14ce8e";
const EVENTS: &str = "4d866c3f8374f150df63c09f8edf00828d751c3dd871387b19014ec66f880255";
const DESCRIPTOR: &str = "4852f319cee3d56a2aae2e20e4e963d1fc7f094da407ecb432bf64c83d6791ef";
const REPLACEMENT: &str = "a5a224dc78b2a47b62ae0c0685f3aa0a7b64cc6a5414e0291e5d42f2b06579ec";

fn accepted(handoff: &mut Handoff, output: PathBuf, events: bool) -> Box<PreparedBuild> {
    let request = handoff
        .select(musicalqlang::compile(SOURCE, None).unwrap(), output, events)
        .unwrap();
    let result = std::thread::spawn(move || request.build().unwrap())
        .join()
        .unwrap();
    assert!(handoff.publish(result).is_ok());
    handoff.take_ready().unwrap()
}

fn stage(image: &[u8], path: &Path, admitted: &str) -> io::Result<()> {
    if sha256(image) != admitted {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "image does not match admission",
        ));
    }
    let mut staged = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(path)?;
    staged.write_all(image)?;
    staged.sync_all()
}

fn hold(image: &Path, admitted: &str) -> io::Result<File> {
    let mut file = OpenOptions::new().read(true).share_mode(1).open(image)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    if sha256(&bytes) != admitted {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "staged image does not match admission",
        ));
    }
    Ok(file)
}

#[test]
fn only_the_admitted_worker_bytes_reach_the_staged_path() {
    let output = env::var_os("C255_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::temp_dir().join(format!("musicalq-handoff-intake-{}", std::process::id()))
        });
    fs::create_dir(&output).unwrap();
    let mut handoff = Handoff::default();
    let ordinary = accepted(&mut handoff, output.join("ordinary"), false);
    let events = accepted(&mut handoff, output.join("events"), true);
    assert_eq!(ordinary.descriptor(), events.descriptor());
    assert_eq!(sha256(ordinary.descriptor()), DESCRIPTOR);

    let path = output.join("staged-ordinary.dll");
    assert_eq!(
        stage(events.image(), &path, ORDINARY).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(!path.exists());
    let mut copied = ordinary.image().to_vec();
    *copied.last_mut().unwrap() ^= 1;
    assert_eq!(
        stage(&copied, &path, ORDINARY).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(!path.exists());
    stage(ordinary.image(), &path, ORDINARY).unwrap();
    let held = hold(&path, ORDINARY).unwrap();
    assert_eq!(
        hold(&path, EVENTS).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    let writer = OpenOptions::new().write(true).open(&path).unwrap_err();
    assert_eq!(writer.raw_os_error(), Some(32));
    assert_eq!(fs::read(&path).unwrap(), ordinary.image());
    drop(held);
    stage(events.image(), &output.join("staged-events.dll"), EVENTS).unwrap();
    println!("staged {ORDINARY} {EVENTS}; same descriptor {DESCRIPTOR}; two faults refused before staging");
}

#[test]
#[ignore = "requires C255 reviewed linked-image admission and bounded native launch"]
fn pinned_host_prepares_the_admitted_handoff_images() {
    let stage =
        PathBuf::from(env::var_os("C255_HELD").expect("C255 reviewed staging directory required"));
    let ordinary = stage.join("staged-ordinary.dll");
    let events = stage.join("staged-events.dll");
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let ordinary_hold = hold(&ordinary, ORDINARY).unwrap();
    let events_hold = hold(&events, EVENTS).unwrap();
    let original = unsafe { Module::load(&ordinary) }.unwrap();
    let instance = original.instance(48_000.0, 64).unwrap();
    instance.check_identity(&program, &ordinary).unwrap();
    let before = instance.state_bits().to_vec();
    assert!(original.event_requirements().is_none());
    assert_eq!(
        hold(&ordinary, EVENTS).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    let candidate = unsafe { Module::load(&events) }.unwrap();
    assert!(candidate.event_requirements().is_some());
    assert!(candidate.instance(48_000.0, 0).is_err());
    assert_eq!(instance.state_bits(), before);
    let replacement = candidate.instance(48_000.0, 64).unwrap();
    replacement.check_identity(&program, &events).unwrap();
    assert_eq!(replacement.state_bits(), before);
    assert_eq!(instance.state_bits(), before);
    drop(replacement);
    drop(instance);
    drop(candidate);
    drop(original);
    drop(events_hold);
    drop(ordinary_hold);
    println!("both exact public images prepared; wrong role and invalid capacity preserved the original instance");
}

fn caller_mode() -> u32 {
    let mut value = 0;
    unsafe {
        std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags))
    };
    value
}

fn set_caller_mode(value: u32) {
    unsafe {
        std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags, readonly))
    };
}

fn capture_block(
    out: &mut File,
    instance: &mut Instance<'_>,
    start: usize,
    frames: usize,
    caller: u32,
    events: Option<&[Event]>,
) {
    let fraction: Vec<f32> = (start..start + frames)
        .map(|i| (((i * 11 + 5) % 37) as i32 - 8) as f32 / 16.0)
        .collect();
    let phase: Vec<f32> = (start..start + frames)
        .map(|i| (((i * 13 + 3) % 133) as i32 - 66) as f32 / 32.0)
        .collect();
    let before = instance.state_bits().to_vec();
    let mut left = vec![f32::from_bits(0x7fc0_2390); frames];
    let mut right = left.clone();
    let inputs = [&fraction[..], &phase[..]];
    let mut outputs = [&mut left[..], &mut right[..]];
    let prior = caller_mode();
    set_caller_mode(caller);
    let status = match events {
        Some(events) => instance.process_channels_events(&inputs, &mut outputs, events),
        None => instance.process_channels(&inputs, &mut outputs),
    };
    let actual = caller_mode();
    set_caller_mode(prior);
    assert_eq!((status, actual), (0, caller));
    for word in [start as u32, frames as u32, status as u32, actual]
        .into_iter()
        .chain(before)
        .chain(instance.state_bits().iter().copied())
        .chain(left.iter().chain(&right).map(|sample| sample.to_bits()))
    {
        out.write_all(&word.to_le_bytes()).unwrap();
    }
}

#[test]
#[ignore = "requires C256 reviewed linked-image admission and bounded callback plan"]
fn switches_at_a_declared_boundary_after_a_refused_prepare() {
    let directory = PathBuf::from(env::var_os("C255_HELD").unwrap());
    let output = PathBuf::from(env::var_os("C256_CAPTURE").unwrap());
    let ordinary_path = directory.join("staged-ordinary.dll");
    let events_path = directory.join("staged-events.dll");
    let ordinary_hold = hold(&ordinary_path, ORDINARY).unwrap();
    let events_hold = hold(&events_path, EVENTS).unwrap();
    let mut capture = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output)
        .unwrap();
    capture.write_all(b"MQC256\0\x01").unwrap();
    capture.write_all(ORDINARY.as_bytes()).unwrap();
    capture.write_all(EVENTS.as_bytes()).unwrap();
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let ordinary = unsafe { Module::load(&ordinary_path) }.unwrap();
    let mut active = ordinary.instance(48_000.0, 64).unwrap();
    active.check_identity(&program, &ordinary_path).unwrap();
    capture_block(&mut capture, &mut active, 0, 5, 0x1f80, None);

    let candidate = unsafe { Module::load(&events_path) }.unwrap();
    let prefix = active.state_bits().to_vec();
    assert!(candidate.instance(48_000.0, 0).is_err());
    assert_eq!(active.state_bits(), prefix);
    capture_block(&mut capture, &mut active, 5, 7, 0x7fe5, None);
    let mut next = candidate.instance(48_000.0, 64).unwrap();
    next.check_identity(&program, &events_path).unwrap();
    assert_ne!(next.state_bits(), active.state_bits());
    drop(active);
    drop(ordinary);
    drop(ordinary_hold);

    let events = [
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
            offset: 2,
            index: 0,
            value: 0.75,
        },
    ];
    capture_block(&mut capture, &mut next, 12, 5, 0x9fc0, Some(&events));
    capture_block(&mut capture, &mut next, 17, 6, 0x7fe5, Some(&[]));
    drop(next);
    drop(candidate);
    drop(events_hold);
    capture.sync_all().unwrap();
}

fn capture_wrong_owner(
    out: &mut File,
    role: u32,
    receiver: &mut Instance<'_>,
    checkpoint: &InstanceCheckpoint<'_>,
) {
    assert_eq!(receiver.set_param(0, -0.75), 0);
    let before = receiver.state_bits().to_vec();
    assert_eq!(
        receiver.restore_checkpoint(checkpoint),
        Err(CheckpointError::ModuleMismatch)
    );
    let after = receiver.state_bits();
    assert_eq!(after, before);
    for word in [role, 1]
        .into_iter()
        .chain(before)
        .chain(after.iter().copied())
    {
        out.write_all(&word.to_le_bytes()).unwrap();
    }
}

#[test]
#[ignore = "requires C257 reviewed linked-image admission and bounded checkpoint plan"]
fn continues_a_checkpoint_only_with_its_loaded_owner() {
    let directory = PathBuf::from(env::var_os("C255_HELD").unwrap());
    let ordinary_path = directory.join("staged-ordinary.dll");
    let events_path = directory.join("staged-events.dll");
    let copied_path = PathBuf::from(env::var_os("C257_COPY").unwrap());
    assert_ne!(
        fs::canonicalize(&events_path).unwrap(),
        fs::canonicalize(&copied_path).unwrap()
    );
    let _ordinary_hold = hold(&ordinary_path, ORDINARY).unwrap();
    let _events_hold = hold(&events_path, EVENTS).unwrap();
    let _copied_hold = hold(&copied_path, EVENTS).unwrap();
    let mut capture = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(env::var_os("C257_CAPTURE").unwrap())
        .unwrap();
    capture.write_all(b"MQC257\0\x01").unwrap();
    capture.write_all(ORDINARY.as_bytes()).unwrap();
    capture.write_all(EVENTS.as_bytes()).unwrap();
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let event_module = unsafe { Module::load(&events_path) }.unwrap();
    let ordinary_module = unsafe { Module::load(&ordinary_path) }.unwrap();
    let separate_module = unsafe { Module::load(&copied_path) }.unwrap();
    assert!(event_module.event_requirements().is_some());
    assert!(ordinary_module.event_requirements().is_none());
    assert!(separate_module.event_requirements().is_some());

    let mut active = event_module.instance(48_000.0, 64).unwrap();
    let mut sibling = event_module.instance(48_000.0, 32).unwrap();
    active.check_identity(&program, &events_path).unwrap();
    sibling.check_identity(&program, &events_path).unwrap();
    let prefix = [Event {
        offset: 2,
        index: 0,
        value: -0.5,
    }];
    capture_block(&mut capture, &mut active, 0, 7, 0x7fe5, Some(&prefix));
    let checkpoint = active.checkpoint();
    assert_eq!(
        (checkpoint.state_bytes(), checkpoint.max_frames()),
        (28, 64)
    );
    assert_eq!(sibling.state_bits()[1], 32);
    sibling.restore_checkpoint(&checkpoint).unwrap();
    assert_eq!(sibling.state_bits(), active.state_bits());

    let mut ordinary = ordinary_module.instance(48_000.0, 24).unwrap();
    let mut separate = separate_module.instance(48_000.0, 48).unwrap();
    ordinary.check_identity(&program, &ordinary_path).unwrap();
    separate.check_identity(&program, &copied_path).unwrap();
    capture_wrong_owner(&mut capture, 1, &mut ordinary, &checkpoint);
    capture_wrong_owner(&mut capture, 2, &mut separate, &checkpoint);
    drop(checkpoint);

    let whole = [
        Event {
            offset: 5,
            index: 0,
            value: -0.75,
        },
        Event {
            offset: 5,
            index: 0,
            value: 0.25,
        },
        Event {
            offset: 11,
            index: 0,
            value: 0.75,
        },
    ];
    capture_block(&mut capture, &mut active, 7, 13, 0x1f80, Some(&whole));
    capture_block(&mut capture, &mut sibling, 7, 5, 0x9fc0, Some(&[]));
    let tail = [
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
            offset: 6,
            index: 0,
            value: 0.75,
        },
    ];
    capture_block(&mut capture, &mut sibling, 12, 8, 0x7fe5, Some(&tail));
    assert_eq!(active.state_bits(), sibling.state_bits());
    capture.sync_all().unwrap();
}

#[test]
#[ignore = "requires C259 reviewed linked-image admission and bounded slot selection plan"]
fn a_control_thread_selects_only_at_native_callback_boundaries() {
    use std::sync::mpsc::sync_channel;

    let directory = PathBuf::from(env::var_os("C255_HELD").unwrap());
    let ordinary_path = directory.join("staged-ordinary.dll");
    let events_path = directory.join("staged-events.dll");
    let _ordinary_hold = hold(&ordinary_path, ORDINARY).unwrap();
    let _events_hold = hold(&events_path, EVENTS).unwrap();
    let mut capture = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(env::var_os("C259_CAPTURE").unwrap())
        .unwrap();
    capture.write_all(b"MQC259\0\x01").unwrap();
    capture.write_all(ORDINARY.as_bytes()).unwrap();
    capture.write_all(EVENTS.as_bytes()).unwrap();
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let ordinary = unsafe { Module::load(&ordinary_path) }.unwrap();
    let event_module = unsafe { Module::load(&events_path) }.unwrap();
    let mut first = ordinary.instance(48_000.0, 64).unwrap();
    let mut second = event_module.instance(48_000.0, 64).unwrap();
    first.check_identity(&program, &ordinary_path).unwrap();
    second.check_identity(&program, &events_path).unwrap();
    let (mut control, mut selector) = connection(Slot::First);

    let (advance, schedule) = sync_channel(0);
    let (ack, ready) = sync_channel(0);
    let producer = std::thread::spawn(move || {
        schedule.recv().unwrap();
        control.request(Slot::Second).unwrap();
        assert_eq!(control.take_receipt(), None);
        ack.send(()).unwrap();

        schedule.recv().unwrap();
        assert_eq!(
            control.take_receipt(),
            Some(Receipt::Selected(Slot::Second))
        );
        control.request(Slot::First).unwrap();
        assert!(control.cancel());
        ack.send(()).unwrap();

        schedule.recv().unwrap();
        assert_eq!(
            control.take_receipt(),
            Some(Receipt::Cancelled(Slot::First))
        );
        control.request(Slot::First).unwrap();
        ack.send(()).unwrap();

        schedule.recv().unwrap();
        assert_eq!(control.take_receipt(), Some(Receipt::Selected(Slot::First)));
    });

    let events = [Event {
        offset: 0,
        index: 0,
        value: -0.5,
    }];
    let mut dispatch = |slot, start, frames, caller, events: &[Event]| {
        let (role, instance) = match slot {
            Slot::First => (1u32, &mut first),
            Slot::Second => (2u32, &mut second),
        };
        capture.write_all(&role.to_le_bytes()).unwrap();
        capture_block(
            &mut capture,
            instance,
            start,
            frames,
            caller,
            (slot == Slot::Second).then_some(events),
        );
    };
    let slot = selector.begin_callback();
    advance.send(()).unwrap();
    ready.recv().unwrap();
    dispatch(slot, 0, 5, 0x1f80, &[]);

    dispatch(selector.begin_callback(), 5, 7, 0x9fc0, &events);
    advance.send(()).unwrap();
    ready.recv().unwrap();
    dispatch(selector.begin_callback(), 12, 5, 0x7fe5, &[]);

    advance.send(()).unwrap();
    ready.recv().unwrap();
    dispatch(selector.begin_callback(), 17, 6, 0x1f80, &[]);
    advance.send(()).unwrap();
    producer.join().unwrap();
    capture.sync_all().unwrap();
}

fn capture_slot_block(
    out: &mut File,
    (role, instance): (u32, &mut Instance<'_>),
    (start, frames, mode): (usize, usize, u32),
    events: Option<&[Event]>,
) {
    out.write_all(&role.to_le_bytes()).unwrap();
    capture_block(out, instance, start, frames, mode, events);
}

fn capture_writer_probe(out: &mut File, path: &Path, expected: u32) {
    let status = match OpenOptions::new().write(true).open(path) {
        Ok(_) => 0,
        Err(error) => error.raw_os_error().unwrap() as u32,
    };
    assert_eq!(status, expected);
    out.write_all(&status.to_le_bytes()).unwrap();
}

#[test]
#[ignore = "requires C260 reviewed linked-image admission and bounded retirement plan"]
fn closed_connection_precedes_inactive_retirement_and_replacement() {
    let inputs = PathBuf::from(env::var_os("C255_HELD").unwrap());
    let ordinary_path = inputs.join("staged-ordinary.dll");
    let retained_event_path = inputs.join("staged-events.dll");
    let replacement_path = PathBuf::from(env::var_os("C260_REPLACEMENT").unwrap());
    let retirement_path = PathBuf::from(env::var_os("C260_RETIRED_COPY").unwrap());
    stage(
        &fs::read(&retained_event_path).unwrap(),
        &retirement_path,
        EVENTS,
    )
    .unwrap();
    let ordinary_hold = hold(&ordinary_path, ORDINARY).unwrap();
    let event_hold = hold(&retirement_path, EVENTS).unwrap();
    let mut capture = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(env::var_os("C260_CAPTURE").unwrap())
        .unwrap();
    capture.write_all(b"MQC260\0\x01").unwrap();
    for identity in [ORDINARY, EVENTS, REPLACEMENT] {
        capture.write_all(identity.as_bytes()).unwrap();
    }

    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let ordinary = unsafe { Module::load(&ordinary_path) }.unwrap();
    let retiring = unsafe { Module::load(&retirement_path) }.unwrap();
    let mut active = ordinary.instance(48_000.0, 64).unwrap();
    let mut inactive = retiring.instance(48_000.0, 64).unwrap();
    active.check_identity(&program, &ordinary_path).unwrap();
    inactive.check_identity(&program, &retirement_path).unwrap();

    let (mut old_control, mut old_selector) = connection(Slot::First);
    assert_eq!(old_selector.begin_callback(), Slot::First);
    capture_slot_block(&mut capture, (1, &mut active), (0, 5, 0x1f80), None);
    old_control.request(Slot::Second).unwrap();
    assert_eq!(old_selector.begin_callback(), Slot::Second);
    assert_eq!(
        old_control.take_receipt(),
        Some(Receipt::Selected(Slot::Second))
    );
    let old_event = [Event {
        offset: 1,
        index: 0,
        value: -0.5,
    }];
    capture_slot_block(
        &mut capture,
        (2, &mut inactive),
        (5, 3, 0x9fc0),
        Some(&old_event),
    );
    old_control.request(Slot::First).unwrap();
    assert_eq!(old_selector.begin_callback(), Slot::First);
    assert_eq!(
        old_control.take_receipt(),
        Some(Receipt::Selected(Slot::First))
    );
    capture_slot_block(&mut capture, (1, &mut active), (8, 4, 0x7fe5), None);

    let continuing_state = active.state_bits().to_vec();
    old_control.request(Slot::Second).unwrap();
    assert_eq!(old_control.take_receipt(), None);
    drop(old_selector);
    assert_eq!(
        old_control.take_receipt(),
        Some(Receipt::Closed(Slot::Second))
    );
    assert_eq!(old_control.request(Slot::Second), Err(RequestError::Closed));
    capture.write_all(&1u32.to_le_bytes()).unwrap();
    capture_writer_probe(&mut capture, &retirement_path, 32);
    drop(inactive);
    capture_writer_probe(&mut capture, &retirement_path, 32);
    drop(retiring);
    capture_writer_probe(&mut capture, &retirement_path, 32);
    drop(event_hold);
    capture_writer_probe(&mut capture, &retirement_path, 0);
    assert_eq!(sha256(&fs::read(&retirement_path).unwrap()), EVENTS);

    let replacement_hold = hold(&replacement_path, REPLACEMENT).unwrap();
    let replacement = unsafe { Module::load(&replacement_path) }.unwrap();
    let mut next = replacement.instance(48_000.0, 64).unwrap();
    next.check_identity(&program, &replacement_path).unwrap();
    let (mut control, mut selector) = connection(Slot::First);
    assert_eq!(old_control.request(Slot::Second), Err(RequestError::Closed));
    assert_eq!(old_control.take_receipt(), None);
    assert_eq!(selector.begin_callback(), Slot::First);
    assert_eq!(active.state_bits(), continuing_state);
    capture_slot_block(&mut capture, (1, &mut active), (12, 7, 0x1f80), None);
    control.request(Slot::Second).unwrap();
    assert_eq!(selector.begin_callback(), Slot::Second);
    assert_eq!(
        control.take_receipt(),
        Some(Receipt::Selected(Slot::Second))
    );
    let replacement_events = [Event {
        offset: 0,
        index: 0,
        value: 0.75,
    }];
    capture_slot_block(
        &mut capture,
        (3, &mut next),
        (19, 5, 0x9fc0),
        Some(&replacement_events),
    );
    assert_eq!(selector.begin_callback(), Slot::Second);
    capture_slot_block(&mut capture, (3, &mut next), (24, 6, 0x7fe5), Some(&[]));
    drop(selector);
    drop(next);
    drop(replacement);
    drop(replacement_hold);
    drop(active);
    drop(ordinary);
    drop(ordinary_hold);
    capture.sync_all().unwrap();
}
