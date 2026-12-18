use super::{
    env, fs, hold, Instance, Module, OpenOptions, Path, PathBuf, RequestError, Slot, Write,
};
use musicalqcompiler::public_handoff::boundary::migration::{
    migration_connection, MigrationAnchor, MigrationReceipt,
};

pub(super) const OLD: &str = "8a15d6135e502a1b7276f32929a35d45556dd0e57a53cb168e9530fcc14eea27";
pub(super) const NEW: &str = "3e69f323202d848b9feb26a38f85e12d5ec82b6adec8a5fac862709ad8213bb5";
pub(super) const OLD_CHECKPOINT: &str =
    "2a4928bf57dec80a22a0114b4f5caf00acd51780768f50c7a8431d124ade6a2f";
pub(super) const NEW_CHECKPOINT: &str =
    "4f02d501059100162ead6df2a3ae36328f0bf5a9c5f8d7fb4843c2b0809b24e6";

fn path(variable: &str) -> PathBuf {
    env::var_os(variable).unwrap().into()
}

pub(super) fn read_state(path: &Path, digest: &str, n: usize) -> Vec<u32> {
    let _hold = hold(path, digest).unwrap();
    let envelope = fs::read(path).unwrap();
    envelope[envelope.len() - n * 4..]
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect()
}

pub(super) fn prepared<'a>(module: &'a Module, words: &[u32]) -> Instance<'a> {
    let mut instance = module.instance(48000.0, 64).unwrap();
    // The reviewed C269 envelope and held image bind these exact words.
    let imported = unsafe { instance.import_checkpoint_words(words) }.unwrap();
    instance.restore_checkpoint(&imported).unwrap();
    assert_eq!(instance.state_bits(), words);
    instance
}

pub(super) fn dispatch(instance: &mut Instance<'_>, samples: &mut [f32]) {
    assert_eq!(instance.process_events(None, samples, &[]), 0);
}

pub(super) fn samples(out: &mut impl Write, label: &str, samples: &[f32]) {
    write!(out, "{label}").unwrap();
    for sample in samples {
        write!(out, " {:08x}", sample.to_bits()).unwrap();
    }
    writeln!(out).unwrap();
}

fn record(out: &mut impl Write, label: &str, selected: Slot, receipt: MigrationReceipt) {
    writeln!(out, "{label} {selected:?} {receipt:?}").unwrap();
}

#[test]
#[ignore = "requires C270 held linked images, canonical checkpoints and native admission"]
fn guarded_activation_matches_both_loaded_owners_frame_and_words() {
    let old_path = path("C270_OLD");
    let new_path = path("C270_NEW");
    let _old_hold = hold(&old_path, OLD).unwrap();
    let _new_hold = hold(&new_path, NEW).unwrap();
    let old = unsafe { Module::load(&old_path) }.unwrap();
    let new = unsafe { Module::load(&new_path) }.unwrap();
    let foreign = unsafe { Module::load(&old_path) }.unwrap();
    let source =
        musicalqlang::compile(include_str!("../../docs/development/C269/old.aud"), None).unwrap();
    let target =
        musicalqlang::compile(include_str!("../../docs/development/C269/new.aud"), None).unwrap();
    old.instance(48000.0, 64)
        .unwrap()
        .check_identity(&source, &old_path)
        .unwrap();
    new.instance(48000.0, 64)
        .unwrap()
        .check_identity(&target, &new_path)
        .unwrap();
    let old_words = read_state(&path("C270_OLD_CHECKPOINT"), OLD_CHECKPOINT, 14);
    let new_words = read_state(&path("C270_NEW_CHECKPOINT"), NEW_CHECKPOINT, 16);
    let anchor = || MigrationAnchor {
        frame: 7,
        source: &old,
        source_words: &old_words,
        target: &new,
        target_words: &new_words,
    };
    let mut capture = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C270_CAPTURE"))
        .unwrap();
    writeln!(capture, "c270-migration-boundary 1").unwrap();
    for block in [1, 7] {
        let mut source = old.instance(48000.0, 64).unwrap();
        let mut target = prepared(&new, &new_words);
        let (mut control, mut boundary) = migration_connection(anchor());
        let mut prefix = [0.0; 7];
        control.request().unwrap();
        let slot = boundary.begin_callback(0, &source, &target);
        let receipt = control.take_receipt().unwrap();
        assert_eq!(
            (slot, receipt),
            (Slot::First, MigrationReceipt::AnchorMismatch)
        );
        record(&mut capture, &format!("early-{block}"), slot, receipt);
        dispatch(&mut source, &mut prefix[..4]);
        assert_eq!(boundary.begin_callback(4, &source, &target), Slot::First);
        dispatch(&mut source, &mut prefix[4..]);
        samples(&mut capture, &format!("prefix-{block}"), &prefix);
        assert_eq!(source.state_bits(), old_words);
        assert_eq!(target.state_bits(), new_words);
        control.request().unwrap();
        assert_eq!(control.request(), Err(RequestError::Busy));
        let slot = boundary.begin_callback(7, &source, &target);
        let receipt = control.take_receipt().unwrap();
        assert_eq!((slot, receipt), (Slot::Second, MigrationReceipt::Activated));
        record(&mut capture, &format!("activate-{block}"), slot, receipt);
        let mut suffix = [0.0; 25];
        for (index, part) in suffix.chunks_mut(block).enumerate() {
            if index != 0 {
                assert_eq!(
                    boundary.begin_callback((7 + index * block) as u64, &source, &target),
                    Slot::Second
                );
            }
            dispatch(&mut target, part);
        }
        assert_eq!(source.state_bits(), old_words);
        assert!(control.take_receipt().is_none());
        samples(&mut capture, &format!("suffix-{block}"), &suffix);
    }

    for label in ["stale-source", "stale-target", "foreign-owner", "cancelled"] {
        let mut source = prepared(&old, &old_words);
        let mut target = prepared(&new, &new_words);
        let foreign_source = prepared(&foreign, &old_words);
        let (mut control, mut boundary) = migration_connection(anchor());
        if label == "stale-source" {
            assert_eq!(source.set_param(0, 2.0), 0);
        }
        if label == "stale-target" {
            assert_eq!(target.set_param(0, 2.0), 0);
        }
        let before_target = target.state_bits().to_vec();
        control.request().unwrap();
        if label == "cancelled" {
            assert!(control.cancel());
        }
        let observed = if label == "foreign-owner" {
            &foreign_source
        } else {
            &source
        };
        assert_eq!(observed.state_bits()[5], 7);
        let slot = boundary.begin_callback(7, observed, &target);
        let receipt = control.take_receipt().unwrap();
        let expected = if label == "cancelled" {
            MigrationReceipt::Cancelled
        } else {
            MigrationReceipt::AnchorMismatch
        };
        assert_eq!((slot, receipt), (Slot::First, expected));
        assert!(control.take_receipt().is_none());
        let mut continued = [0.0];
        dispatch(&mut source, &mut continued);
        assert_eq!(target.state_bits(), before_target);
        record(&mut capture, label, slot, receipt);
        samples(&mut capture, &format!("{label}-old"), &continued);
    }
    capture.sync_all().unwrap();
    println!("C270 verified boundary activation and previous-slot continuation");
}
