use super::{
    c273_retirement::{mapped, ns, pace, wide, writer_status},
    c278_mono_replay::{NEW, OLD, SWAP},
    env, fs, hold, sha256, stage, Event, Instance, OpenOptions, PathBuf, Slot, Write,
};
use musicalqcompiler::public_handoff::{
    boundary::migration::MigrationReceipt,
    catch_up::ReplayBlock,
    committed_tape::{TapeBudget, TapeRecorder},
    replay_worker::{ReplayConfig, ReplayHandoff, ReplayImage},
};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(super) const FRAMES: usize = 64;
const SOURCE_CALLBACKS: usize = 4;
const TARGET_CALLBACKS: usize = 128;
const TOTAL: usize = SOURCE_CALLBACKS + TARGET_CALLBACKS;
const SECOND_TAPE_START: u64 = (2 * FRAMES) as u64;
const SWITCH_FRAME: usize = SOURCE_CALLBACKS * FRAMES;

fn path(key: &str) -> PathBuf {
    env::var_os(key).unwrap().into()
}

pub(super) struct Callback {
    pub(super) slot: Slot,
    pub(super) due: u64,
    pub(super) entered: u64,
    pub(super) returned: u64,
    pub(super) state: [u32; 9],
    pub(super) pcm: [f32; FRAMES],
}

pub(super) fn dispatch(
    instance: &mut Instance<'_>,
    slot: Slot,
    origin: Instant,
    index: usize,
    recorder: Option<&mut TapeRecorder<'_>>,
) -> Callback {
    let frame = index * FRAMES;
    let input =
        std::array::from_fn::<_, FRAMES, _>(|i| (((frame + i) % 17) as i32 - 8) as f32 * 0.125);
    let (gain, bias) = if slot == Slot::First { (0, 1) } else { (1, 0) };
    let phase = index % 4;
    let events = [
        Event {
            offset: 0,
            index: gain,
            value: [0.5, 1.0, 1.5, 2.0][phase],
        },
        Event {
            offset: 0,
            index: bias,
            value: [0.25, -0.5, 0.75, -1.0][phase],
        },
        Event {
            offset: 37,
            index: gain,
            value: [0.25, 0.75, 1.25, 1.75][phase],
        },
    ];
    let mut pcm = [f32::from_bits(0x7fc0_0279); FRAMES];
    let due = pace(origin, frame);
    let entered = ns(origin.elapsed());
    let status = instance.process_events(Some(&input), &mut pcm, &events);
    let returned = ns(origin.elapsed());
    assert_eq!(status, 0);
    if let Some(recorder) = recorder {
        recorder
            .record_after_callback(
                instance,
                status,
                ReplayBlock {
                    start_frame: frame as u64,
                    frames: FRAMES,
                    input: Some(&input),
                    events: &events,
                },
            )
            .unwrap();
    }
    Callback {
        slot,
        due,
        entered,
        returned,
        state: instance.state_bits().try_into().unwrap(),
        pcm,
    }
}

#[test]
#[ignore = "requires C279 admitted mono images and a bounded paced native run"]
fn paced_input_replay_switches_and_retires_exact_old_image() {
    let old_path = path("C279_OLD");
    let old_copy = path("C279_OLD_COPY");
    let new_path = path("C279_NEW");
    let _original_hold = hold(&old_path, OLD).unwrap();
    stage(&fs::read(&old_path).unwrap(), &old_copy, OLD).unwrap();
    let old_name = wide(&old_copy);
    let new_name = wide(&new_path);
    assert!(!mapped(&old_name));
    let old = unsafe { ReplayImage::open(&old_copy, OLD, 4608) }.unwrap();
    let new = unsafe { ReplayImage::open(&new_path, NEW, 4608) }.unwrap();
    assert!(mapped(&old_name) && mapped(&new_name));
    assert_eq!(writer_status(&old_copy), 32);

    let old_seed = old.module().instance(48000.0, FRAMES as u32).unwrap();
    let new_seed = new.module().instance(48000.0, FRAMES as u32).unwrap();
    let mut live = old.module().instance(48000.0, FRAMES as u32).unwrap();
    let mut handoff = ReplayHandoff::new(&old, &new);
    let budget = TapeBudget {
        frames: 2 * FRAMES,
        blocks: 2,
        events: 6,
    };
    let mut initial = TapeRecorder::new(old.module(), 0, budget).unwrap();
    let mut next = TapeRecorder::new(old.module(), SECOND_TAPE_START, budget).unwrap();
    let mut callbacks = Vec::with_capacity(TOTAL);
    let origin = Instant::now() + Duration::from_millis(5);
    for index in 0..2 {
        callbacks.push(dispatch(
            &mut live,
            Slot::First,
            origin,
            index,
            Some(&mut initial),
        ));
    }
    let work = handoff
        .submit(
            initial.seal(SECOND_TAPE_START).unwrap(),
            &old_seed,
            &new_seed,
            &live,
            ReplayConfig {
                frame_budget: SWITCH_FRAME as u64,
                sample_rate: 48000.0,
                frame_capacity: FRAMES as u32,
                parameter_mapping: &SWAP,
            },
        )
        .unwrap();
    let first_ticket = work.ticket();
    let (begin, started) = mpsc::channel();
    let (publish, allowed) = mpsc::channel();
    let worker = thread::spawn(move || {
        begin.send(()).unwrap();
        let receipt = work.run().unwrap();
        allowed.recv().unwrap();
        receipt
    });
    started.recv().unwrap();
    for index in 2..SOURCE_CALLBACKS {
        callbacks.push(dispatch(
            &mut live,
            Slot::First,
            origin,
            index,
            Some(&mut next),
        ));
    }
    publish.send(()).unwrap();
    let late = worker.join().unwrap();
    let late_marks = (late.frontier_frame(), late.remaining_frames());
    assert_eq!(late_marks, (SECOND_TAPE_START, SECOND_TAPE_START));
    assert!(late_marks.0 < SWITCH_FRAME as u64 && mapped(&old_name));
    let work = handoff
        .continue_from(late, next.seal(SWITCH_FRAME as u64).unwrap(), &live)
        .unwrap();
    assert!(!handoff.cancel(&first_ticket));
    let ready = thread::spawn(move || work.run()).join().unwrap().unwrap();
    let ready_marks = (ready.frontier_frame(), ready.remaining_frames());
    assert_eq!(ready_marks, (SWITCH_FRAME as u64, 0));
    let last_source = live.state_bits().to_vec();
    let (mut target, mut activation) = handoff.accept(ready).unwrap();
    let warmed = <[u32; 9]>::try_from(target.state_bits()).unwrap();
    let (mut control, mut guard) = activation.connection().unwrap();
    control.request().unwrap();
    let switch = guard.begin_callback(SWITCH_FRAME as u64, &live, &target);
    assert_eq!(switch, Slot::Second);
    assert_eq!(control.take_receipt(), Some(MigrationReceipt::Activated));
    callbacks.push(dispatch(
        &mut target,
        switch,
        origin,
        SOURCE_CALLBACKS,
        None,
    ));
    assert_eq!(live.state_bits(), last_source);
    assert!(guard.finish_activation().is_ok());
    assert!(mapped(&old_name) && mapped(&new_name));
    assert_eq!(writer_status(&old_copy), 32);
    drop(activation);
    drop(handoff);
    drop(old_seed);
    drop(live);
    let release_started = ns(origin.elapsed());
    drop(old);
    let released = ns(origin.elapsed());
    assert!(!mapped(&old_name) && mapped(&new_name));
    assert_eq!(writer_status(&old_copy), 0);
    assert_eq!(sha256(&fs::read(&old_copy).unwrap()), OLD);
    for index in SOURCE_CALLBACKS + 1..TOTAL {
        callbacks.push(dispatch(&mut target, Slot::Second, origin, index, None));
    }
    assert_eq!(callbacks.len(), TOTAL);
    assert!(!mapped(&old_name) && mapped(&new_name));

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C279_CAPTURE"))
        .unwrap();
    writeln!(out, "c279-paced-replay 1").unwrap();
    writeln!(out, "receipt {} {}", late_marks.0, late_marks.1).unwrap();
    writeln!(out, "receipt {} {}", ready_marks.0, ready_marks.1).unwrap();
    writeln!(out, "switch {SWITCH_FRAME} Second Activated").unwrap();
    writeln!(out, "retire {release_started} {released} 1 32 0 0 1").unwrap();
    write!(out, "warmed").unwrap();
    for word in warmed {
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
}
