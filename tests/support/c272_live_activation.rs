use super::{
    c270_migration_boundary::{
        dispatch, prepared, read_state, samples, NEW, NEW_CHECKPOINT, OLD, OLD_CHECKPOINT,
    },
    env, hold, Module, OpenOptions, PathBuf, Slot, Write,
};
use musicalqcompiler::public_handoff::boundary::{
    migration::{migration_connection, MigrationAnchor, MigrationReceipt},
    snapshot::{snapshot_connection, SnapshotReceipt},
};

fn path(variable: &str) -> PathBuf {
    env::var_os(variable).unwrap().into()
}

#[test]
#[ignore = "requires C272 bound live and migrated checkpoint artifacts"]
fn live_migration_selects_only_the_matching_source_frontier() {
    let old_path = path("C272_OLD");
    let new_path = path("C272_NEW");
    let _old_hold = hold(&old_path, OLD).unwrap();
    let _new_hold = hold(&new_path, NEW).unwrap();
    let old = unsafe { Module::load(&old_path) }.unwrap();
    let new = unsafe { Module::load(&new_path) }.unwrap();
    let snapshot = read_state(&path("C272_LIVE_CHECKPOINT"), OLD_CHECKPOINT, 14);
    let migrated = read_state(&path("C272_MIGRATED_CHECKPOINT"), NEW_CHECKPOINT, 16);
    let mut capture = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C272_CAPTURE"))
        .unwrap();
    writeln!(capture, "c272-live-activation 1").unwrap();
    for advance in [false, true] {
        let mut source = old.instance(48000.0, 64).unwrap();
        let mut target = prepared(&new, &migrated);
        let (mut capture_control, mut capture_boundary) = snapshot_connection(&old);
        capture_control.request().unwrap();
        let mut prefix = [0.0; 7];
        dispatch(&mut source, &mut prefix);
        capture_boundary.after_callback(7, &source);
        let mut words = [0; 14];
        assert_eq!(
            capture_control.take(&mut words),
            Ok(Some(SnapshotReceipt::Captured { frame: 7 }))
        );
        assert_eq!(words.as_slice(), snapshot);
        let (mut control, mut boundary) = migration_connection(MigrationAnchor {
            frame: 7,
            source: &old,
            source_words: &words,
            target: &new,
            target_words: &migrated,
        });
        let mut frame = 7;
        if advance {
            let mut continued = [0.0; 3];
            dispatch(&mut source, &mut continued);
            frame += continued.len() as u64;
            capture_boundary.after_callback(frame, &source);
            assert_ne!(source.state_bits(), words);
            samples(&mut capture, "advanced-prefix", &continued);
        }
        control.request().unwrap();
        let selected = boundary.begin_callback(frame, &source, &target);
        let receipt = control.take_receipt().unwrap();
        let label = if advance { "advanced" } else { "matching" };
        writeln!(capture, "{label} {frame} {selected:?} {receipt:?}").unwrap();
        if advance {
            assert_eq!(
                (selected, receipt),
                (Slot::First, MigrationReceipt::AnchorMismatch)
            );
            let mut next = [0.0];
            dispatch(&mut source, &mut next);
            assert_eq!(target.state_bits(), migrated);
            samples(&mut capture, "advanced-old", &next);
        } else {
            assert_eq!(
                (selected, receipt),
                (Slot::Second, MigrationReceipt::Activated)
            );
            let mut next = [0.0; 4];
            dispatch(&mut target, &mut next);
            assert_eq!(source.state_bits(), words);
            samples(&mut capture, "matching-new", &next);
        }
        assert_eq!(control.take_receipt(), None);
    }
    capture.sync_all().unwrap();
    println!("C272 checked matching and advanced live frontiers against the same candidate");
}
