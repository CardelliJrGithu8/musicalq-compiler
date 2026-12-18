use super::{
    c270_migration_boundary::{
        dispatch, prepared, read_state, samples, NEW, NEW_CHECKPOINT, OLD, OLD_CHECKPOINT,
    },
    c274_catch_up::words,
    env, hold, Event, Module, OpenOptions, PathBuf, Slot, Write,
};
use musicalqcompiler::public_handoff::{
    boundary::migration::{migration_connection, MigrationAnchor, MigrationReceipt},
    catch_up::{prepare_catch_up, ParameterMapping, ReplayBlock, ReplayPlan, ReplaySeed},
    committed_tape::{TapeBudget, TapeError, TapeRecorder},
};

const BUDGET: TapeBudget = TapeBudget {
    frames: 5,
    blocks: 2,
    events: 6,
};

fn path(var: &str) -> PathBuf {
    env::var_os(var).unwrap().into()
}

#[test]
#[ignore = "requires C275 held images, live checkpoint and native tape admission"]
fn owned_callback_tape_feeds_the_guarded_catch_up() {
    let old_path = path("C275_OLD");
    let new_path = path("C275_NEW");
    let _old_hold = hold(&old_path, OLD).unwrap();
    let _new_hold = hold(&new_path, NEW).unwrap();
    let old = unsafe { Module::load(&old_path) }.unwrap();
    let new = unsafe { Module::load(&new_path) }.unwrap();
    let peer = unsafe { Module::load(&old_path) }.unwrap();
    let old_words = read_state(&path("C275_LIVE_CHECKPOINT"), OLD_CHECKPOINT, 14);
    let new_words = read_state(&path("C275_MIGRATED_CHECKPOINT"), NEW_CHECKPOINT, 16);
    let mut source = old.instance(48000.0, 64).unwrap();
    let mut prefix = [0.0; 7];
    dispatch(&mut source, &mut prefix);
    assert_eq!(source.state_bits(), old_words);
    let old_seed = source.checkpoint();
    let new_seed = prepared(&new, &new_words).checkpoint();
    let mut recorder = TapeRecorder::new(&old, 7, BUDGET).unwrap();
    let mut first = [
        Event {
            offset: 0,
            index: 0,
            value: 0.5,
        },
        Event {
            offset: 0,
            index: 0,
            value: 2.0,
        },
        Event {
            offset: 1,
            index: 0,
            value: 1.5,
        },
    ];
    let mut second = [
        Event {
            offset: 1,
            index: 0,
            value: 0.25,
        },
        Event {
            offset: 2,
            index: 0,
            value: 0.125,
        },
        Event {
            offset: 2,
            index: 0,
            value: 0.5,
        },
    ];
    let mut during = [0.0; 5];
    let mut start = 7;
    for (count, events) in [(2, first.as_mut_slice()), (3, second.as_mut_slice())] {
        let range = start - 7..start - 7 + count;
        let status = source.process_events(None, &mut during[range], events);
        assert_eq!(status, 0);
        recorder
            .record_after_callback(
                &source,
                status,
                ReplayBlock {
                    start_frame: start as u64,
                    frames: count,
                    input: None,
                    events,
                },
            )
            .unwrap();
        start += count;
        events.fill(Event::default());
    }
    let frontier = source.state_bits().to_vec();
    let tape = recorder.seal(start as u64).unwrap();
    let blocks: Vec<_> = tape.blocks().collect();
    assert_eq!(
        (tape.checkpoint_frame(), tape.frontier_frame(), blocks.len()),
        (7, 12, 2)
    );

    let foreign = prepared(&peer, &frontier);
    assert_eq!(foreign.state_bits(), frontier);
    let mut recorder = TapeRecorder::new(&old, 7, BUDGET).unwrap();
    let block = || ReplayBlock { ..blocks[0] };
    assert_eq!(
        recorder.record_after_callback(&foreign, 0, block()),
        Err(TapeError::OwnerMismatch)
    );
    assert_eq!(
        recorder.record_after_callback(&source, 0, block()),
        Err(TapeError::OwnerMismatch)
    );
    assert_eq!(recorder.seal(7).err(), Some(TapeError::OwnerMismatch));

    let mut recorder = TapeRecorder::new(&old, 7, BUDGET).unwrap();
    assert_eq!(
        recorder.record_after_callback(&source, 0, ReplayBlock { ..blocks[1] }),
        Err(TapeError::Position)
    );
    assert_eq!(recorder.seal(7).err(), Some(TapeError::Position));
    let mut recorder = TapeRecorder::new(
        &old,
        7,
        TapeBudget {
            events: 2,
            ..BUDGET
        },
    )
    .unwrap();
    assert_eq!(
        recorder.record_after_callback(&source, 0, block()),
        Err(TapeError::EventBudget)
    );
    assert_eq!(recorder.seal(7).err(), Some(TapeError::EventBudget));
    assert_eq!(
        TapeRecorder::new(&old, 7, BUDGET).unwrap().seal(12).err(),
        Some(TapeError::Incomplete)
    );

    let status = source.process_events(None, &mut [0.0; 65], &[]);
    assert_eq!(status, 2);
    let mut recorder = TapeRecorder::new(&old, 12, BUDGET).unwrap();
    let fault = TapeError::Uncommitted { status };
    assert_eq!(
        recorder.record_after_callback(
            &source,
            status,
            ReplayBlock {
                start_frame: 12,
                ..block()
            }
        ),
        Err(fault)
    );
    assert_eq!(recorder.seal(12).err(), Some(fault));
    assert_eq!(source.state_bits(), frontier);

    let mut target = prepare_catch_up(
        ReplaySeed {
            module: tape.source(),
            checkpoint: &old_seed,
        },
        ReplaySeed {
            module: &new,
            checkpoint: &new_seed,
        },
        &ReplayPlan {
            checkpoint_frame: tape.checkpoint_frame(),
            frontier_frame: tape.frontier_frame(),
            frame_budget: 5,
            sample_rate: 48000.0,
            frame_capacity: 64,
            blocks: &blocks,
            parameter_mapping: &[ParameterMapping {
                source: 0,
                target: 0,
            }],
            frontier_source_words: &frontier,
        },
    )
    .unwrap();
    let target_words = target.state_bits().to_vec();
    let (mut control, mut guard) = migration_connection(MigrationAnchor {
        frame: tape.frontier_frame(),
        source: tape.source(),
        source_words: &frontier,
        target: &new,
        target_words: &target_words,
    });
    control.request().unwrap();
    let slot = guard.begin_callback(tape.frontier_frame(), &source, &target);
    let receipt = control.take_receipt().unwrap();
    assert_eq!((slot, receipt), (Slot::Second, MigrationReceipt::Activated));
    let mut after = [0.0; 4];
    dispatch(&mut target, &mut after);
    assert_eq!(source.state_bits(), frontier);
    assert!(guard.finish_activation().is_ok());

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C275_CAPTURE"))
        .unwrap();
    writeln!(out, "c275-committed-tape 1").unwrap();
    writeln!(out, "frontier {}", tape.frontier_frame()).unwrap();
    writeln!(out, "selected {slot:?} {receipt:?}").unwrap();
    samples(&mut out, "prefix", &prefix);
    samples(&mut out, "during", &during);
    words(&mut out, "source", &frontier);
    words(&mut out, "candidate", &target_words);
    samples(&mut out, "after", &after);
    for block in tape.blocks() {
        for event in block.events {
            writeln!(
                out,
                "event {} {} {} {:08x}",
                block.start_frame,
                event.offset,
                event.index,
                event.value.to_bits()
            )
            .unwrap();
        }
    }
    out.sync_all().unwrap();
    println!("C275 retained events after caller overwrite and refused five invalid recordings");
}
