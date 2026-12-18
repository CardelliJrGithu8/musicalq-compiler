use super::{
    c270_migration_boundary::samples, c274_catch_up::words, env, hold, Event, Module, OpenOptions,
    PathBuf, Write,
};
use musicalqcompiler::public_handoff::committed_tape::{
    StereoReplayBlock, StereoTapeRecorder, TapeBudget, TapeError, TapeRecorder,
};

const DIGEST: &str = "cafb142433a8a242ff42a0a1434aa6c097fdcee355201d6910c27912edefdf54";
const BUDGET: TapeBudget = TapeBudget {
    frames: 5,
    blocks: 2,
    events: 4,
};

fn path(name: &str) -> PathBuf {
    env::var_os(name).unwrap().into()
}

#[test]
#[ignore = "requires the C239 admitted planar image and a bounded C280 native job"]
fn owned_planar_tape_retains_lane_order_and_refuses_a_short_second_lane() {
    let image = path("C280_IMAGE");
    let _file = hold(&image, DIGEST).unwrap();
    let module = unsafe { Module::load(&image) }.unwrap();
    let mut live = module.instance(48000.0, 64).unwrap();
    assert_eq!(live.channels(), (2, 2));
    assert_eq!(
        TapeRecorder::new(&module, 0, BUDGET).err(),
        Some(TapeError::UnsupportedSource)
    );
    let mut recorder = StereoTapeRecorder::new(&module, 0, BUDGET).unwrap();
    let mut short = StereoTapeRecorder::new(&module, 0, BUDGET).unwrap();
    let mut rejected = StereoTapeRecorder::new(&module, 5, BUDGET).unwrap();
    let mut input = [
        [1.0, -0.0, 0.375, 0.125, 0.25],
        [0.875, 0.0, 0.25, -0.125, 0.5],
    ];
    let event = |offset, value| Event {
        offset,
        index: 0,
        value,
    };
    let mut scheduled = [
        [event(1, 0.25), event(1, 1.5)],
        [event(0, 0.5), event(2, 2.0)],
    ];
    let mut original = [[0.0; 5]; 2];
    for (range, events) in [0..2, 2..5].into_iter().zip(&mut scheduled) {
        let [left, right] = &mut input;
        let [first, second] = &mut original;
        let start_frame = range.start as u64;
        let frames = range.len();
        let inputs = [&left[range.clone()], &right[range.clone()]];
        let status = live.process_channels_events(
            &inputs,
            &mut [&mut first[range.clone()], &mut second[range.clone()]],
            events,
        );
        assert_eq!(status, 0);
        let block = || StereoReplayBlock {
            start_frame,
            frames,
            inputs,
            events,
        };
        recorder
            .record_after_callback(&live, status, block())
            .unwrap();
        if start_frame == 0 {
            short.record_after_callback(&live, status, block()).unwrap();
        } else {
            let malformed = StereoReplayBlock {
                inputs: [inputs[0], &inputs[1][..2]],
                ..block()
            };
            assert_eq!(
                short.record_after_callback(&live, status, malformed),
                Err(TapeError::BlockShape)
            );
            assert_eq!(
                short.record_after_callback(&live, status, block()),
                Err(TapeError::BlockShape)
            );
        }
        left[range.clone()].fill(117.0);
        right[range].fill(-121.0);
        events.fill(Event::default());
    }
    assert_eq!(short.seal(2).err(), Some(TapeError::BlockShape));
    let tape = recorder.seal(5).unwrap();
    assert!(std::ptr::eq(tape.source(), &module));
    assert_eq!(
        (
            tape.checkpoint_frame(),
            tape.frontier_frame(),
            tape.blocks().len()
        ),
        (0, 5, 2)
    );
    let live_words = live.state_bits().to_vec();
    let mut guard_l = [f32::from_bits(0x7fc0_0280); 2];
    let mut guard_r = [f32::from_bits(0x7fc0_0281); 2];
    let wrong = [&[0.5, 0.75][..], &[1.0][..]];
    let status = live.process_channels_events(&wrong, &mut [&mut guard_l, &mut guard_r], &[]);
    assert_eq!(status, 3);
    assert_eq!(guard_l.map(f32::to_bits), [0x7fc0_0280; 2]);
    assert_eq!(guard_r.map(f32::to_bits), [0x7fc0_0281; 2]);
    assert_eq!(live.state_bits(), live_words);
    let failure = TapeError::Uncommitted { status };
    assert_eq!(
        rejected.record_after_callback(
            &live,
            status,
            StereoReplayBlock {
                start_frame: 5,
                frames: 2,
                inputs: wrong,
                events: &[],
            }
        ),
        Err(failure)
    );
    assert_eq!(rejected.seal(5).err(), Some(failure));

    let mut repeat = module.instance(48000.0, 64).unwrap();
    let mut replay = [[0.0; 5]; 2];
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C280_CAPTURE"))
        .unwrap();
    writeln!(out, "c280-stereo-tape 1").unwrap();
    for block in tape.blocks() {
        writeln!(out, "block {} {}", block.start_frame, block.frames).unwrap();
        samples(&mut out, "left-input", block.inputs[0]);
        samples(&mut out, "right-input", block.inputs[1]);
        for event in block.events {
            writeln!(
                out,
                "event {} {} {:08x}",
                event.offset,
                event.index,
                event.value.to_bits()
            )
            .unwrap();
        }
        let start = block.start_frame as usize;
        let range = start..start + block.frames;
        let [left, right] = &mut replay;
        assert_eq!(
            repeat.process_channels_events(
                &block.inputs,
                &mut [&mut left[range.clone()], &mut right[range]],
                block.events,
            ),
            0
        );
    }
    assert_eq!(repeat.state_bits(), live_words);
    words(&mut out, "live-state", &live_words);
    words(&mut out, "replay-state", repeat.state_bits());
    for (live, replay) in original.iter().zip(replay) {
        assert_eq!(live.map(f32::to_bits), replay.map(f32::to_bits));
        samples(&mut out, "live-output", live);
        samples(&mut out, "replay-output", &replay);
    }
    writeln!(out, "refused mono-shape short-lane native-{status}").unwrap();
    out.sync_all().unwrap();
}
