use super::{
    c270_migration_boundary::samples, c274_catch_up::words, c278_mono_replay::OLD as MONO, env,
    Event, Instance, Module, OpenOptions, PathBuf, Slot, Write,
};
use musicalqcompiler::public_handoff::{
    boundary::migration::MigrationReceipt,
    catch_up::{CatchUpError, ParameterMapping},
    committed_tape::{CommittedStereoTape, StereoReplayBlock, StereoTapeRecorder, TapeBudget},
    replay_worker::{ReplayConfig, ReplayError, ReplayHandoff, ReplayImage},
};

const SOURCE: &str = "cafb142433a8a242ff42a0a1434aa6c097fdcee355201d6910c27912edefdf54";
const TARGET: &str = "066eb470f2aaa33da4dfe27e970c0ddd8cdf8a8a47f8b586e0128d783ed2a39b";

fn path(name: &str) -> PathBuf {
    env::var_os(name).unwrap().into()
}

fn capture<'image, const FRAMES: usize>(
    module: &'image Module,
    live: &mut Instance<'_>,
    from: u64,
    mut inputs: [[f32; FRAMES]; 2],
    mut events: [Event; 2],
) -> (CommittedStereoTape<'image>, [[f32; FRAMES]; 2]) {
    let mut recorder = StereoTapeRecorder::new(
        module,
        from,
        TapeBudget {
            frames: FRAMES,
            blocks: 1,
            events: events.len(),
        },
    )
    .unwrap();
    let mut pcm = [[0.0; FRAMES]; 2];
    let [left, right] = &mut pcm;
    let status =
        live.process_channels_events(&[&inputs[0], &inputs[1]], &mut [left, right], &events);
    assert_eq!(status, 0);
    recorder
        .record_after_callback(
            live,
            status,
            StereoReplayBlock {
                start_frame: from,
                frames: FRAMES,
                inputs: [&inputs[0], &inputs[1]],
                events: &events,
            },
        )
        .unwrap();
    inputs.fill([123.0; FRAMES]);
    events.fill(Event::default());
    (recorder.seal(from + FRAMES as u64).unwrap(), pcm)
}

#[test]
#[ignore = "requires two admitted planar event images and a bounded native C281 job"]
fn stereo_worker_continues_and_activates_the_exact_target() {
    let old = unsafe { ReplayImage::open(&path("C281_SOURCE"), SOURCE, 8704) }.unwrap();
    let new = unsafe { ReplayImage::open(&path("C281_TARGET"), TARGET, 8192) }.unwrap();
    let mono = unsafe { ReplayImage::open(&path("C281_MONO"), MONO, 4608) }.unwrap();
    let source_seed = old.module().instance(48000.0, 64).unwrap();
    let target_seed = new.module().instance(48000.0, 64).unwrap();
    let mono_seed = mono.module().instance(48000.0, 64).unwrap();
    let mut live = old.module().instance(48000.0, 64).unwrap();
    assert_eq!(source_seed.channels(), (2, 2));
    assert_eq!(target_seed.channels(), (2, 2));
    let mut handoff = ReplayHandoff::new(&old, &new);
    let config = || ReplayConfig {
        frame_budget: 5,
        sample_rate: 48000.0,
        frame_capacity: 64,
        parameter_mapping: &[ParameterMapping {
            source: 0,
            target: 0,
        }],
    };
    let mut incompatible = ReplayHandoff::new(&old, &mono);
    let empty = StereoTapeRecorder::new(
        old.module(),
        0,
        TapeBudget {
            frames: 0,
            blocks: 0,
            events: 0,
        },
    )
    .unwrap()
    .seal(0)
    .unwrap();
    assert_eq!(
        incompatible
            .submit_stereo(empty, &source_seed, &mono_seed, &live, config())
            .err(),
        Some(ReplayError::Replay(CatchUpError::Contract))
    );
    assert_eq!(live.state_bits(), source_seed.state_bits());
    let event = |offset, value| Event {
        offset,
        index: 0,
        value,
    };
    let (first, prefix) = capture(
        old.module(),
        &mut live,
        0,
        [[1.0, -0.0], [0.875, 0.0]],
        [event(1, 0.25), event(1, 1.5)],
    );
    let request = handoff
        .submit_stereo(first, &source_seed, &target_seed, &live, config())
        .unwrap();
    let ticket = request.ticket();
    let worker = std::thread::spawn(move || request.run());
    let (second, source_suffix) = capture(
        old.module(),
        &mut live,
        2,
        [[0.375, 0.125, 0.25], [0.25, -0.125, 0.5]],
        [event(0, 0.5), event(2, 2.0)],
    );
    let first = worker.join().unwrap().unwrap();
    let first_marks = (first.frontier_frame(), first.remaining_frames());
    assert_eq!(first_marks, (2, 3));
    let request = handoff.continue_stereo_from(first, second, &live).unwrap();
    assert!(!handoff.cancel(&ticket));
    let ready = std::thread::spawn(move || request.run())
        .join()
        .unwrap()
        .unwrap();
    let second_marks = (ready.frontier_frame(), ready.remaining_frames());
    assert_eq!(second_marks, (5, 0));
    let (mut target, mut activation) = handoff.accept(ready).unwrap();
    let source_words = live.state_bits().to_vec();
    let warmed = target.state_bits().to_vec();
    let (mut control, mut guard) = activation.connection().unwrap();
    control.request().unwrap();
    let selected = guard.begin_callback(5, &live, &target);
    let activated = control.take_receipt().unwrap();
    assert_eq!(
        (selected, activated),
        (Slot::Second, MigrationReceipt::Activated)
    );
    let mut suffix = [[0.0; 3]; 2];
    let [left, right] = &mut suffix;
    assert_eq!(
        target.process_channels_events(
            &[&[0.5, -0.625, 0.75], &[-0.125, 0.5, -1.0]],
            &mut [left, right],
            &[event(0, 0.25), event(0, 1.0), event(2, -0.5)],
        ),
        0
    );
    assert_eq!(live.state_bits(), source_words);
    assert_ne!(suffix[0].map(f32::to_bits), suffix[1].map(f32::to_bits));
    assert!(guard.finish_activation().is_ok());

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C281_CAPTURE"))
        .unwrap();
    writeln!(out, "c281-stereo-worker 1").unwrap();
    writeln!(out, "refused mono-target").unwrap();
    for (frame, remaining) in [first_marks, second_marks] {
        writeln!(out, "receipt {frame} {remaining}").unwrap();
    }
    writeln!(out, "selected {selected:?} {activated:?}").unwrap();
    words(&mut out, "source", &source_words);
    words(&mut out, "warm", &warmed);
    words(&mut out, "after", target.state_bits());
    for lane in 0..2 {
        samples(&mut out, "source-prefix", &prefix[lane]);
        samples(&mut out, "source-suffix", &source_suffix[lane]);
        samples(&mut out, "target-suffix", &suffix[lane]);
    }
    out.sync_all().unwrap();
}
