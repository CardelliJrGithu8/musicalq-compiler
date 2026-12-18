use super::{
    c270_migration_boundary::samples, c274_catch_up::words, env, Event, Instance, Module,
    OpenOptions, PathBuf, Slot, Write,
};
use musicalqcompiler::public_handoff::{
    boundary::migration::MigrationReceipt,
    catch_up::{CatchUpError, ParameterMapping, ReplayBlock},
    committed_tape::{CommittedTape, TapeBudget, TapeRecorder},
    replay_worker::{ReplayConfig, ReplayError, ReplayHandoff, ReplayImage},
};

pub(super) const OLD: &str = "8c5a563476fcbfd4e4908ca4c1ecb0725a604e45cc918f5127842d602b3be533";
pub(super) const NEW: &str = "86fba679d02ec6f810e540c753fd566fad920b377388edd6fa914d72669a83c9";
pub(super) const SWAP: [ParameterMapping; 2] = [
    ParameterMapping {
        source: 0,
        target: 1,
    },
    ParameterMapping {
        source: 1,
        target: 0,
    },
];
const POSITIONAL: [ParameterMapping; 2] = [
    ParameterMapping {
        source: 0,
        target: 0,
    },
    ParameterMapping {
        source: 1,
        target: 1,
    },
];

fn path(name: &str) -> PathBuf {
    env::var_os(name).unwrap().into()
}

fn capture(module: &Module) -> (CommittedTape<'_>, Instance<'_>, [f32; 5]) {
    let mut live = module.instance(48000.0, 64).unwrap();
    let mut recorder = TapeRecorder::new(
        module,
        0,
        TapeBudget {
            frames: 5,
            blocks: 2,
            events: 8,
        },
    )
    .unwrap();
    let event = |offset, index, value| Event {
        offset,
        index,
        value,
    };
    let mut input = [1.0, -2.0, 0.25, -0.0, 3.0];
    let mut batches = [
        [
            event(0, 0, 2.0),
            event(0, 1, 0.5),
            event(1, 0, 0.5),
            event(1, 0, 1.5),
        ],
        [
            event(0, 1, -1.0),
            event(1, 0, 2.0),
            event(1, 1, 0.125),
            event(2, 0, 0.75),
        ],
    ];
    let mut output = [0.0; 5];
    for (range, events) in [0..2, 2..5].into_iter().zip(&mut batches) {
        let start_frame = range.start as u64;
        let frames = range.len();
        let input = &mut input[range.clone()];
        let status = live.process_events(Some(input), &mut output[range], events);
        assert_eq!(status, 0);
        recorder
            .record_after_callback(
                &live,
                status,
                ReplayBlock {
                    start_frame,
                    frames,
                    input: Some(input),
                    events,
                },
            )
            .unwrap();
        input.fill(123.0);
        events.fill(Event::default());
    }
    let tape = recorder.seal(5).unwrap();
    let exact_input: Vec<_> = tape
        .blocks()
        .flat_map(|block| block.input.unwrap().iter().map(|sample| sample.to_bits()))
        .collect();
    assert_eq!(
        exact_input,
        [1.0f32, -2.0, 0.25, -0.0, 3.0].map(f32::to_bits)
    );
    (tape, live, output)
}

#[test]
#[ignore = "requires C278 exact linked images and bounded native admission"]
fn mono_input_replay_uses_stable_id_mapping_between_distinct_indices() {
    let old = unsafe { ReplayImage::open(&path("C278_OLD"), OLD, 4608) }.unwrap();
    let new = unsafe { ReplayImage::open(&path("C278_NEW"), NEW, 4608) }.unwrap();
    let old_seed = old.module().instance(48000.0, 64).unwrap();
    let new_seed = new.module().instance(48000.0, 64).unwrap();
    let mut handoff = ReplayHandoff::new(&old, &new);
    let launch = |handoff: &mut ReplayHandoff<'_, '_>, mapping: &[ParameterMapping]| {
        let (tape, live, prefix) = capture(old.module());
        let work = handoff
            .submit(
                tape,
                &old_seed,
                &new_seed,
                &live,
                ReplayConfig {
                    frame_budget: 5,
                    sample_rate: 48000.0,
                    frame_capacity: 64,
                    parameter_mapping: mapping,
                },
            )
            .unwrap();
        let ticket = work.ticket();
        let result = std::thread::spawn(move || work.run()).join().unwrap();
        if result.is_err() {
            assert!(handoff.cancel(&ticket));
        }
        (result, live, prefix)
    };
    let (duplicate, _, _) = launch(
        &mut handoff,
        &[
            SWAP[0],
            ParameterMapping {
                source: 1,
                target: 1,
            },
        ],
    );
    assert_eq!(
        duplicate.err(),
        Some(ReplayError::Replay(CatchUpError::ParameterMapping))
    );
    let (missing, _, _) = launch(&mut handoff, &SWAP[..1]);
    assert_eq!(
        missing.err(),
        Some(ReplayError::Replay(CatchUpError::UnmappedParameter {
            block: 0,
            event: 1
        }))
    );
    let suffix = |target: &mut Instance| {
        let mut output = [0.0; 3];
        assert_eq!(
            target.process_events(Some(&[2.0, -1.0, 0.5]), &mut output, &[]),
            0
        );
        output
    };

    let (positional, positional_live, positional_pcm) = launch(&mut handoff, &POSITIONAL);
    let (mut positional_target, _) = handoff.accept(positional.unwrap()).unwrap();
    let positional_state = positional_target.state_bits().to_vec();
    let positional_suffix = suffix(&mut positional_target);
    let (mapped, live, prefix) = launch(&mut handoff, &SWAP);
    assert_eq!(live.state_bits(), positional_live.state_bits());
    assert_eq!(prefix.map(f32::to_bits), positional_pcm.map(f32::to_bits));
    let (mut target, mut activation) = handoff.accept(mapped.unwrap()).unwrap();
    let source_words = live.state_bits().to_vec();
    let candidate_words = target.state_bits().to_vec();
    assert_ne!(candidate_words, positional_state);
    let (mut control, mut guard) = activation.connection().unwrap();
    control.request().unwrap();
    let selection = guard.begin_callback(5, &live, &target);
    let receipt = control.take_receipt().unwrap();
    assert_eq!(
        (selection, receipt),
        (Slot::Second, MigrationReceipt::Activated)
    );
    let switched = suffix(&mut target);
    assert_ne!(
        switched.map(f32::to_bits),
        positional_suffix.map(f32::to_bits)
    );
    assert_eq!(live.state_bits(), source_words);
    assert!(guard.finish_activation().is_ok());

    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path("C278_CAPTURE"))
        .unwrap();
    writeln!(out, "c278-mono-replay 1").unwrap();
    writeln!(out, "refused duplicate-target unmapped-event").unwrap();
    writeln!(out, "selected {selection:?} {receipt:?}").unwrap();
    samples(&mut out, "source-pcm", &prefix);
    words(&mut out, "source-state", &source_words);
    words(&mut out, "target-state", &candidate_words);
    words(&mut out, "positional-state", &positional_state);
    samples(&mut out, "target-pcm", &switched);
    samples(&mut out, "positional-pcm", &positional_suffix);
    out.sync_all().unwrap();
}
