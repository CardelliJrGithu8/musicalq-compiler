use super::{OpenStage, ReplayError, ReplayImage};
use musicalqlang::host::{Event, Instance};
use std::{
    env,
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const OLD: &str = "8c5a563476fcbfd4e4908ca4c1ecb0725a604e45cc918f5127842d602b3be533";
const NEW: &str = "86fba679d02ec6f810e540c753fd566fad920b377388edd6fa914d72669a83c9";
const FRAMES: usize = 64;
const CALLBACKS: usize = 96;
const REUSES: usize = 8;
const BYTES: u64 = 4608;
const RATE: u64 = 48000;

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

fn mapped(name: &[u16]) -> bool {
    // A presence check only. This test never uses the borrowed handle.
    !unsafe { GetModuleHandleW(name.as_ptr()) }.is_null()
}

fn now(origin: Instant) -> u64 {
    origin.elapsed().as_nanos().try_into().unwrap()
}

struct Callback {
    due: u64,
    entered: u64,
    returned: u64,
    state: [u32; 9],
    pcm: [u32; FRAMES],
}

fn dispatch(
    instance: &mut Instance<'_>,
    origin: Instant,
    block: usize,
    target: bool,
    paced: bool,
) -> Callback {
    let start = block * FRAMES;
    let input: [f32; FRAMES] =
        std::array::from_fn(|i| (((start + i) % 17) as i32 - 8) as f32 * 0.125);
    let (gain, bias) = if target { (1, 0) } else { (0, 1) };
    let phase = block % 4;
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
    let mut pcm = [f32::from_bits(0xdead_beef); FRAMES];
    let due = if paced {
        start as u64 * 1_000_000_000 / RATE
    } else {
        0
    };
    while let Some(remaining) =
        (origin + Duration::from_nanos(due)).checked_duration_since(Instant::now())
    {
        if remaining.is_zero() {
            break;
        }
        thread::sleep(remaining);
    }
    let entered = now(origin);
    let status = instance.process_events(Some(&input), &mut pcm, &events);
    let returned = now(origin);
    assert_eq!(status, 0);
    Callback {
        due,
        entered,
        returned,
        state: instance.state_bits().try_into().unwrap(),
        pcm: pcm.map(f32::to_bits),
    }
}

struct Loaded {
    start: u64,
    timestamps: [u64; 4],
    prepare_start: u64,
    prepared: u64,
    warm: Callback,
}

fn load_and_warm(path: &Path, origin: Instant) -> (ReplayImage, Loaded) {
    let mut timestamps = [0; 4];
    let start = now(origin);
    let image = unsafe {
        ReplayImage::open_observed(path, NEW, BYTES, |phase| {
            timestamps[match phase {
                OpenStage::PathResolved => 0,
                OpenStage::ReadHeld => 1,
                OpenStage::DigestVerified => 2,
                OpenStage::Mapped => 3,
            }] = now(origin);
        })
    }
    .unwrap();
    let prepare_start = now(origin);
    let mut instance = image.module().instance(RATE as f32, FRAMES as u32).unwrap();
    let prepared = now(origin);
    let warm = dispatch(&mut instance, origin, 0, true, false);
    drop(instance);
    (
        image,
        Loaded {
            start,
            timestamps,
            prepare_start,
            prepared,
            warm,
        },
    )
}

fn load_series(path: &Path, origin: Instant) -> (Vec<Loaded>, u64, u64) {
    let name: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    assert!(!mapped(&name));
    let (first, sample) = load_and_warm(path, origin);
    assert!(mapped(&name));
    let mut series = vec![sample];
    for _ in 0..REUSES {
        let (copy, sample) = load_and_warm(path, origin);
        series.push(sample);
        drop(copy);
        assert!(mapped(&name));
    }
    let retire_start = now(origin);
    drop(first);
    let retired = now(origin);
    assert!(!mapped(&name));
    let mut last = None;
    let refused =
        unsafe { ReplayImage::open_observed(path, OLD, BYTES, |stage| last = Some(stage)) };
    assert_eq!(refused.err(), Some(ReplayError::ImageIdentity));
    assert!(matches!(last, Some(OpenStage::ReadHeld)));
    assert!(!mapped(&name));
    (series, retire_start, retired)
}

fn emit(name: &str, index: usize, row: &Callback) {
    print!(
        "C327 callback {name} {index} {} {} {}",
        row.due, row.entered, row.returned
    );
    for word in row.state.iter().chain(&row.pcm) {
        print!(" {word:08x}");
    }
    println!();
}

#[test]
#[ignore = "requires the held C282 admission pair and a bounded native run"]
fn measure_owned_preparation() {
    let old_path = env::var_os("C327_OLD").unwrap();
    let new_path = env::var_os("C327_NEW").unwrap();
    let trial: usize = env::var("C327_TRIAL").unwrap().parse().unwrap();
    assert!(trial < 3);
    let old = unsafe { ReplayImage::open(Path::new(&old_path), OLD, BYTES) }.unwrap();
    let target = Path::new(&new_path);
    println!("C327 trial {trial}");
    for arm in 0..2 {
        let with_load = (arm + trial) % 2 == 1;
        let label = if with_load { "load" } else { "control" };
        let mut instance = old.module().instance(RATE as f32, FRAMES as u32).unwrap();
        let mut rows = Vec::with_capacity(CALLBACKS);
        let origin = Instant::now() + Duration::from_millis(5);
        let loaded = thread::scope(|scope| {
            let (signal, start) = mpsc::channel();
            let worker = with_load.then(|| {
                scope.spawn(move || {
                    start.recv().unwrap();
                    load_series(target, origin)
                })
            });
            for block in 0..CALLBACKS {
                rows.push(dispatch(&mut instance, origin, block, false, true));
                if with_load && block == 7 {
                    signal.send(()).unwrap();
                }
            }
            worker.map(|task| task.join().unwrap())
        });
        if let Some((samples, retire_start, retired)) = loaded {
            for (index, sample) in samples.iter().enumerate() {
                let [path, read, digest, mapped] = sample.timestamps;
                println!(
                    "C327 stage {index} {} {path} {read} {digest} {mapped} {} {} {} {}",
                    sample.start,
                    sample.prepare_start,
                    sample.prepared,
                    sample.warm.entered,
                    sample.warm.returned
                );
                emit("warm", index, &sample.warm);
            }
            println!("C327 retired {retire_start} {retired}");
            println!("C327 refused digest-before-mapping");
        }
        for (index, row) in rows.iter().enumerate() {
            emit(label, index, row);
        }
    }
}
