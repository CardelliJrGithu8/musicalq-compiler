use super::{
    c270_migration_boundary::{prepared, read_state, NEW, NEW_CHECKPOINT, OLD, OLD_CHECKPOINT},
    caller_mode, env, fs, hold, set_caller_mode, sha256, stage, Instance, Module, OpenOptions,
    Path, PathBuf, RequestError, Slot, Write,
};
use musicalqcompiler::public_handoff::boundary::migration::{
    migration_connection, MigrationAnchor, MigrationReceipt,
};
use std::{
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    thread,
    time::{Duration, Instant},
};

const TARGET_CALLBACKS: usize = 512;
const FRAMES: usize = 64;
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

fn path(var: &str) -> PathBuf {
    env::var_os(var).unwrap().into()
}

pub(super) fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

pub(super) fn mapped(name: &[u16]) -> bool {
    // A presence probe only. The serial owner controls both module lifetimes
    // and the returned handle is never used.
    !unsafe { GetModuleHandleW(name.as_ptr()) }.is_null()
}

pub(super) fn writer_status(path: &Path) -> u32 {
    match OpenOptions::new().write(true).open(path) {
        Ok(_) => 0,
        Err(error) => error.raw_os_error().unwrap().try_into().unwrap(),
    }
}

pub(super) fn ns(elapsed: Duration) -> u64 {
    elapsed.as_nanos().try_into().unwrap()
}

pub(super) fn pace(origin: Instant, frame: usize) -> u64 {
    let elapsed = Duration::from_nanos(frame as u64 * 1_000_000_000 / 48_000);
    let due = origin + elapsed;
    while let Some(remaining) = due.checked_duration_since(Instant::now()) {
        if remaining.is_zero() {
            break;
        }
        thread::sleep(remaining);
    }
    ns(elapsed)
}

struct Callback {
    slot: Slot,
    frame: usize,
    count: usize,
    due: u64,
    entered: u64,
    returned: u64,
    status: i32,
    mxcsr: u32,
    state: [u32; 16],
    pcm: [f32; FRAMES],
}

fn dispatch(
    records: &mut Vec<Callback>,
    instance: &mut Instance<'_>,
    slot: Slot,
    origin: Instant,
    frame: usize,
    count: usize,
    due: u64,
) {
    let mut pcm = [f32::from_bits(0x7fc0_2730); FRAMES];
    let mut state = [0; 16];
    let initial_mode = caller_mode();
    let mode = MODES[records.len() % MODES.len()];
    set_caller_mode(mode);
    let entered = ns(origin.elapsed());
    let status = instance.process_events(None, &mut pcm[..count], &[]);
    let returned = ns(origin.elapsed());
    let mxcsr = caller_mode();
    set_caller_mode(initial_mode);
    assert_eq!((status, mxcsr), (0, mode));
    let current = instance.state_bits();
    state[..current.len()].copy_from_slice(current);
    records.push(Callback {
        slot,
        frame,
        count,
        due,
        entered,
        returned,
        status,
        mxcsr,
        state,
        pcm,
    });
}

fn assert_retained<T>(result: Result<(), T>) -> T {
    match result {
        Ok(()) => panic!("retired a source that still owns the active slot"),
        Err(guard) => guard,
    }
}

fn append_records(out: &mut impl Write, records: &[Callback]) {
    for (index, record) in records.iter().enumerate() {
        write!(
            out,
            "callback {index} {:?} {} {} {} {} {} {} {:08x}",
            record.slot,
            record.frame,
            record.count,
            record.due,
            record.entered,
            record.returned,
            record.status,
            record.mxcsr
        )
        .unwrap();
        let state_len = if record.slot == Slot::First { 14 } else { 16 };
        for word in &record.state[..state_len] {
            write!(out, " {word:08x}").unwrap();
        }
        for sample in &record.pcm[..record.count] {
            write!(out, " {:08x}", sample.to_bits()).unwrap();
        }
        writeln!(out).unwrap();
    }
}

#[test]
#[ignore = "requires C273 held images, checkpoints and native retirement admission"]
fn releases_inactive_source_between_paced_destination_callbacks() {
    let old_path = path("C273_OLD");
    let old_copy = path("C273_OLD_COPY");
    let new_path = path("C273_NEW");
    let _original_hold = hold(&old_path, OLD).unwrap();
    let new_hold = hold(&new_path, NEW).unwrap();
    stage(&fs::read(&old_path).unwrap(), &old_copy, OLD).unwrap();
    let old_hold = hold(&old_copy, OLD).unwrap();
    let old_name = wide(&old_copy);
    let new_name = wide(&new_path);
    assert!(!mapped(&old_name));
    let old = unsafe { Module::load(&old_copy) }.unwrap();
    let new = unsafe { Module::load(&new_path) }.unwrap();
    assert!(mapped(&old_name) && mapped(&new_name));
    let old_words = read_state(&path("C273_LIVE_CHECKPOINT"), OLD_CHECKPOINT, 14);
    let new_words = read_state(&path("C273_MIGRATED_CHECKPOINT"), NEW_CHECKPOINT, 16);
    let mut source = old.instance(48000.0, 64).unwrap();
    let mut target = prepared(&new, &new_words);
    let (mut control, guard) = migration_connection(MigrationAnchor {
        frame: 7,
        source: &old,
        source_words: &old_words,
        target: &new,
        target_words: &new_words,
    });
    let mut guard = assert_retained(guard.finish_activation());
    let mut records = Vec::with_capacity(3 + TARGET_CALLBACKS);
    let origin = Instant::now() + Duration::from_millis(5);
    let mut frame = 0;
    let mut refusals = Vec::with_capacity(2);
    for (index, count) in [4, 2, 1].into_iter().enumerate() {
        if index < 2 {
            control.request().unwrap();
            if index == 0 {
                assert!(control.cancel());
            }
        }
        let due = pace(origin, frame);
        let slot = guard.begin_callback(frame as u64, &source, &target);
        assert_eq!(slot, Slot::First);
        dispatch(&mut records, &mut source, slot, origin, frame, count, due);
        frame += count;
        if index < 2 {
            let receipt = control.take_receipt().unwrap();
            assert_eq!(
                receipt,
                if index == 0 {
                    MigrationReceipt::Cancelled
                } else {
                    MigrationReceipt::AnchorMismatch
                }
            );
            refusals.push(receipt);
            guard = assert_retained(guard.finish_activation());
        }
    }
    assert_eq!(source.state_bits(), old_words);
    assert_eq!(target.state_bits(), new_words);
    control.request().unwrap();
    for _ in 0..2 {
        let due = pace(origin, frame);
        let slot = guard.begin_callback(frame as u64, &source, &target);
        assert_eq!(slot, Slot::Second);
        dispatch(&mut records, &mut target, slot, origin, frame, FRAMES, due);
        frame += FRAMES;
    }
    assert_eq!(source.state_bits(), old_words);

    let mut release = Vec::with_capacity(4);
    let mut probe = |name| {
        let elapsed = ns(origin.elapsed());
        release.push((name, elapsed, mapped(&old_name), writer_status(&old_copy)));
    };
    assert!(guard.finish_activation().is_ok());
    probe("guard");
    assert_eq!(control.request(), Err(RequestError::Closed));
    let activation = control.take_receipt();
    assert_eq!(activation, Some(MigrationReceipt::Activated));
    assert_eq!(control.take_receipt(), None);
    drop(source);
    probe("instance");
    drop(old);
    probe("module");
    drop(old_hold);
    probe("file");
    assert_eq!(sha256(&fs::read(&old_copy).unwrap()), OLD);
    assert_eq!(
        release
            .iter()
            .map(|&(_, _, loaded, access)| (loaded, access))
            .collect::<Vec<_>>(),
        [(true, 32), (true, 32), (false, 32), (false, 0)]
    );

    for _ in 2..TARGET_CALLBACKS {
        let due = pace(origin, frame);
        dispatch(
            &mut records,
            &mut target,
            Slot::Second,
            origin,
            frame,
            FRAMES,
            due,
        );
        frame += FRAMES;
    }
    let end = (
        u8::from(mapped(&old_name)),
        u8::from(mapped(&new_name)),
        writer_status(&new_path),
    );
    assert_eq!(end, (0, 1, 32));
    assert_eq!(records.len(), 3 + TARGET_CALLBACKS);
    assert_eq!(control.request(), Err(RequestError::Closed));

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C273_CAPTURE"))
        .unwrap();
    writeln!(out, "c273-retirement 1").unwrap();
    writeln!(out, "refusals {:?} {:?}", refusals[0], refusals[1]).unwrap();
    writeln!(out, "activation {:?}", activation.unwrap()).unwrap();
    for (name, elapsed, loaded, access) in release {
        writeln!(
            out,
            "released {name} {elapsed} {} {access}",
            u8::from(loaded)
        )
        .unwrap();
    }
    writeln!(out, "end {} {} {}", end.0, end.1, end.2).unwrap();
    append_records(&mut out, &records);
    out.sync_all().unwrap();
    drop(target);
    drop(new);
    drop(new_hold);
    println!("C273 released the old owner and continued all paced destination callbacks");
}
