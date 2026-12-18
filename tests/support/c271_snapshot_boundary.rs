use super::{
    c270_migration_boundary::{dispatch, read_state, samples, OLD, OLD_CHECKPOINT},
    env, hold, Module, OpenOptions, PathBuf, RequestError, Write,
};
use musicalqcompiler::public_handoff::boundary::snapshot::{
    snapshot_connection, SnapshotLengthError, SnapshotReceipt,
};

#[test]
#[ignore = "requires C271 held source DLL and native snapshot admission"]
fn captures_committed_words_without_stopping_the_source() {
    let old_path = PathBuf::from(env::var_os("C271_OLD").unwrap());
    let checkpoint = PathBuf::from(env::var_os("C271_CHECKPOINT").unwrap());
    let _old_hold = hold(&old_path, OLD).unwrap();
    let expected = read_state(&checkpoint, OLD_CHECKPOINT, 14);
    let module = unsafe { Module::load(&old_path) }.unwrap();
    let peer = unsafe { Module::load(&old_path) }.unwrap();
    let mut source = module.instance(48000.0, 64).unwrap();
    let mut foreign = peer.instance(48000.0, 64).unwrap();
    let (mut control, mut boundary) = snapshot_connection(&module);
    assert_eq!(control.word_count(), 14);
    let mut capture = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(env::var_os("C271_CAPTURE").unwrap())
        .unwrap();
    writeln!(capture, "c271-live-snapshot 1").unwrap();

    let mut words = [u32::MAX; 14];
    let mut prefix = [0.0; 7];
    dispatch(&mut source, &mut prefix[..4]);
    boundary.after_callback(4, &source);
    assert_eq!(control.take(&mut words), Ok(None));
    assert_eq!(words, [u32::MAX; 14]);
    control.request().unwrap();
    assert_eq!(control.take(&mut words), Ok(None));
    dispatch(&mut source, &mut prefix[4..]);
    assert_eq!(source.state_bits(), expected);
    boundary.after_callback(7, &source);
    assert_eq!(source.state_bits(), expected);
    assert!(!control.cancel());
    assert_eq!(control.request(), Err(RequestError::Busy));
    assert_eq!(
        control.take(&mut words[..13]),
        Err(SnapshotLengthError {
            required: 14,
            provided: 13,
        })
    );
    assert_eq!(words, [u32::MAX; 14]);
    let mut continued = [0.0; 3];
    dispatch(&mut source, &mut continued[..1]);
    boundary.after_callback(8, &source);
    assert_eq!(source.state_bits()[5], 8);
    assert_ne!(source.state_bits(), expected);
    let Some(SnapshotReceipt::Captured { frame }) = control.take(&mut words).unwrap() else {
        panic!("expected a committed capture");
    };
    assert_eq!(frame, 7);
    assert_eq!(words.as_slice(), expected);
    assert_eq!(control.take(&mut words), Ok(None));
    samples(&mut capture, "prefix", &prefix);
    write!(capture, "captured {frame}").unwrap();
    for word in words {
        write!(capture, " {word:08x}").unwrap();
    }
    writeln!(capture).unwrap();

    dispatch(&mut foreign, &mut [0.0; 8]);
    assert_eq!(foreign.state_bits(), source.state_bits());
    control.request().unwrap();
    boundary.after_callback(8, &foreign);
    let foreign_receipt = control.take(&mut words).unwrap().unwrap();
    assert_eq!(foreign_receipt, SnapshotReceipt::OwnerMismatch);
    assert_eq!(words.as_slice(), expected);

    control.request().unwrap();
    assert!(control.cancel());
    dispatch(&mut source, &mut continued[1..2]);
    boundary.after_callback(9, &source);
    let cancelled = control.take(&mut words).unwrap().unwrap();
    assert_eq!(cancelled, SnapshotReceipt::Cancelled);
    assert_eq!(words.as_slice(), expected);

    control.request().unwrap();
    drop(boundary);
    let closed = control.take(&mut words).unwrap().unwrap();
    assert_eq!(closed, SnapshotReceipt::Closed);
    assert_eq!(control.request(), Err(RequestError::Closed));
    assert_eq!(words.as_slice(), expected);
    dispatch(&mut source, &mut continued[2..]);
    assert_eq!(source.state_bits()[5], 10);
    samples(&mut capture, "continued", &continued);
    writeln!(capture, "foreign {foreign_receipt:?}").unwrap();
    writeln!(capture, "cancellation {cancelled:?}").unwrap();
    writeln!(capture, "closure {closed:?}").unwrap();
    capture.sync_all().unwrap();
    println!("C271 captured canonical frame-7 state while native dispatch continued");
}
