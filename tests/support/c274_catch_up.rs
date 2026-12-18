use super::{
    c270_migration_boundary::{
        dispatch, prepared, read_state, samples, NEW, NEW_CHECKPOINT, OLD, OLD_CHECKPOINT,
    },
    env, hold, Event, Instance, Module, OpenOptions, PathBuf, Slot, Write,
};
use musicalqcompiler::public_handoff::{
    boundary::{
        migration::{migration_connection, MigrationAnchor, MigrationReceipt},
        snapshot::{snapshot_connection, SnapshotReceipt},
    },
    catch_up::{
        prepare_catch_up, CatchUpError, ParameterMapping, ReplayBlock, ReplayPlan, ReplaySeed,
    },
};

fn path(var: &str) -> PathBuf {
    env::var_os(var).unwrap().into()
}

fn refuse(result: Result<Instance<'_>, CatchUpError>, expected: CatchUpError) {
    let Err(error) = result else {
        panic!("admitted a defective replay");
    };
    assert_eq!(error, expected);
}

pub(super) fn words(out: &mut impl Write, label: &str, state: &[u32]) {
    write!(out, "{label}").unwrap();
    for word in state {
        write!(out, " {word:08x}").unwrap();
    }
    writeln!(out).unwrap();
}

#[test]
#[ignore = "requires C274 held source, migrated checkpoint and native catch-up admission"]
fn replay_matches_the_later_frontier_and_activates_with_ordered_events() {
    let old_path = path("C274_OLD");
    let new_path = path("C274_NEW");
    let _old_hold = hold(&old_path, OLD).unwrap();
    let _new_hold = hold(&new_path, NEW).unwrap();
    let old = unsafe { Module::load(&old_path) }.unwrap();
    let new = unsafe { Module::load(&new_path) }.unwrap();
    let old_words = read_state(&path("C274_LIVE_CHECKPOINT"), OLD_CHECKPOINT, 14);
    let new_words = read_state(&path("C274_MIGRATED_CHECKPOINT"), NEW_CHECKPOINT, 16);
    let mut source = old.instance(48000.0, 64).unwrap();
    let mut prefix = [0.0; 7];
    dispatch(&mut source, &mut prefix);
    assert_eq!(source.state_bits(), old_words);
    let old_seed = source.checkpoint();
    let new_seed = prepared(&new, &new_words).checkpoint();

    let first = [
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
    let second = [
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
    let mut tape = Vec::with_capacity(2);
    let mut during = [0.0; 5];
    let (mut capture_control, mut capture_boundary) = snapshot_connection(&old);
    let mut frame = 7;
    for (start, count, events) in [(7, 2, first.as_slice()), (9, 3, second.as_slice())] {
        assert_eq!(frame, start);
        if start == 9 {
            capture_control.request().unwrap();
        }
        assert_eq!(
            source.process_events(None, &mut during[start - 7..start - 7 + count], events),
            0
        );
        tape.push(ReplayBlock {
            start_frame: frame as u64,
            frames: count,
            input: None,
            events,
        });
        frame += count;
        capture_boundary.after_callback(frame as u64, &source);
    }
    let mut frontier = [0; 14];
    assert_eq!(
        capture_control.take(&mut frontier),
        Ok(Some(SnapshotReceipt::Captured { frame: 12 }))
    );
    assert_eq!(source.state_bits(), frontier);
    let mapping = [ParameterMapping {
        source: 0,
        target: 0,
    }];
    let plan = ReplayPlan {
        checkpoint_frame: 7,
        frontier_frame: 12,
        frame_budget: 5,
        sample_rate: 48000.0,
        frame_capacity: 64,
        blocks: &tape,
        parameter_mapping: &mapping,
        frontier_source_words: &frontier,
    };
    let prepare = |plan: &ReplayPlan<'_>| {
        prepare_catch_up(
            ReplaySeed {
                module: &old,
                checkpoint: &old_seed,
            },
            ReplaySeed {
                module: &new,
                checkpoint: &new_seed,
            },
            plan,
        )
    };
    refuse(
        prepare(&ReplayPlan {
            frame_budget: 4,
            ..plan
        }),
        CatchUpError::FrameBudget,
    );
    refuse(
        prepare(&ReplayPlan {
            blocks: &tape[1..],
            ..plan
        }),
        CatchUpError::TapePosition { block: 0 },
    );
    refuse(
        prepare(&ReplayPlan {
            parameter_mapping: &[],
            ..plan
        }),
        CatchUpError::UnmappedParameter { block: 0, event: 0 },
    );
    let mut changed = frontier;
    changed[7] ^= 1;
    refuse(
        prepare(&ReplayPlan {
            frontier_source_words: &changed,
            ..plan
        }),
        CatchUpError::SourceDiverged,
    );
    let reversed = [first[2], first[0]];
    let broken = [
        ReplayBlock {
            events: &reversed,
            ..tape[0]
        },
        ReplayBlock { ..tape[1] },
    ];
    refuse(
        prepare(&ReplayPlan {
            blocks: &broken,
            ..plan
        }),
        CatchUpError::InvalidEvent { block: 0, event: 1 },
    );
    assert_eq!(source.state_bits(), frontier);

    let mut candidate = prepare(&plan).unwrap();
    let candidate_words = candidate.state_bits().to_vec();
    assert_eq!(source.state_bits(), frontier);
    let (mut control, mut boundary) = migration_connection(MigrationAnchor {
        frame: frame as u64,
        source: &old,
        source_words: &frontier,
        target: &new,
        target_words: &candidate_words,
    });
    control.request().unwrap();
    let slot = boundary.begin_callback(frame as u64, &source, &candidate);
    let receipt = control.take_receipt().unwrap();
    assert_eq!((slot, receipt), (Slot::Second, MigrationReceipt::Activated));
    let mut next = [0.0; 4];
    dispatch(&mut candidate, &mut next);
    assert_eq!(source.state_bits(), frontier);
    assert!(boundary.finish_activation().is_ok());
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C274_CAPTURE"))
        .unwrap();
    writeln!(out, "c274-catch-up 1").unwrap();
    writeln!(out, "frontier {frame}").unwrap();
    writeln!(out, "selected {slot:?} {receipt:?}").unwrap();
    samples(&mut out, "prefix", &prefix);
    samples(&mut out, "during", &during);
    words(&mut out, "source", &frontier);
    words(&mut out, "candidate", &candidate_words);
    samples(&mut out, "after", &next);
    out.sync_all().unwrap();
    println!("C274 matched the advanced live frontier and refused five defective replays");
}
