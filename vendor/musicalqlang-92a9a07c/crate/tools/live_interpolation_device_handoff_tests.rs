use super::*;
use crate::{
    automation_store::Timeline,
    checkpoint_library::PinnedModule,
    interpolation_checkpoint_store::{Checkpoint, Expected},
    interpolation_session::Session,
    interpolation_session_store::Config,
    prepared_interpolation::{Lowering, Policy},
    streamed_interpolation::{Bridge, BridgePin, Dispatch},
    wasapi::tests::{inject, Call, Injection},
};
use musicalqlang::{
    backend::{Backend, Llvm, LlvmPerFrame},
    compile,
};
use std::path::PathBuf;

pub(super) fn fixture(
    root: &Path,
    capacity: usize,
    source_left: &str,
    source_right: &str,
    backend: &dyn Backend,
    opt: u8,
) -> String {
    let source = format!("processor Stereo {{ param level:f32=0.0 id 10; delay history:sample[{capacity}]; output left:sample; output right:sample; process {{ left={source_left}; right={source_right}; history<-level; }} }}");
    let program = compile(&source, None).unwrap();
    backend.build(&program, root, "target", opt, true).unwrap();
    source
}

fn saved(source: &str, config: Config, cut: u32, next: f32) -> Recipe {
    let program = compile(source, None).unwrap();
    let targets = [
        (0, 10, 0.001f32),
        (cut - 19, 10, 0.003),
        (cut, 10, 0.002),
        (cut + 115, 10, next),
    ]
    .map(|(frame, id, value)| (frame, id, value.to_bits()));
    let durations = [
        (cut - 19, 10, 701.0f32.to_bits()),
        (cut, 10, 511.5f32.to_bits()),
    ];
    Recipe::capture(
        source.into(),
        Timeline::capture(&program, &targets).unwrap().encode(),
        Some(Timeline::capture(&program, &durations).unwrap().encode()),
        None,
        None,
        config,
        vec![Policy {
            id: 10,
            duration_frames: 101,
        }],
    )
    .unwrap()
}

pub(super) fn matches_bytes(path: &Path, expected: &[f32], rate: u32) {
    assert_eq!(
        fs::read(path).unwrap(),
        encode_wav_channels(expected, 2, rate).unwrap()
    );
}

pub(super) fn render(session: &mut Session<'_>, end: u32, block: usize) -> Vec<f32> {
    let mut samples = Vec::new();
    let mut left = vec![0.0; block];
    let mut right = vec![0.0; block];
    while session.position() < u64::from(end) {
        let count = block.min((u64::from(end) - session.position()) as usize);
        session
            .process(&[], &mut [&mut left[..count], &mut right[..count]])
            .unwrap();
        samples.extend(
            left[..count]
                .iter()
                .zip(&right[..count])
                .flat_map(|(&l, &r)| [l, r]),
        );
    }
    samples
}

pub(super) fn session<'a>(
    image: &'a PinnedModule,
    recipe: &Recipe,
    bridge: &'a Bridge,
    pin: &'a BridgePin,
) -> Session<'a> {
    Session::prepare(
        image.module(),
        recipe.program(),
        Some((bridge, pin)),
        recipe.policies(),
        recipe.config().stream(),
        recipe.preset(),
        recipe.targets(),
        recipe.durations(),
        recipe.config().total,
    )
    .unwrap()
}

#[test]
#[ignore = "requires a working Windows default stereo endpoint"]
fn physical_cut_releases_the_source_prefix_before_migrating_and_preserves_refusals() {
    let root = PathBuf::from(std::env::var_os("MQ_HI010_DEVICE_EVIDENCE").unwrap());
    let device = Device::open().unwrap();
    let (rate, primed) = (device.rate, device.capacity);
    drop(device);
    let frames = primed * 5 + 521;
    let cut = primed * 2 + 137;
    let old_dir = root.join("old");
    let new_dir = root.join("new");
    let old = fixture(&old_dir, 5, "tap(history,3.0)", "level*0.25", &Llvm, 3);
    let new = fixture(
        &new_dir,
        5,
        "tap(history,3.0)+level",
        "level*(-0.25)",
        &LlvmPerFrame,
        0,
    );
    let old_image = old_dir.join("target.dll");
    let new_image = new_dir.join("target.dll");
    let old_target = sha256(&fs::read(&old_image).unwrap());
    let new_target = sha256(&fs::read(&new_image).unwrap());
    let old_pin = unsafe { PinnedModule::load_exact(&old_image, &old_target) }.unwrap();
    let new_pin = unsafe { PinnedModule::load_exact(&new_image, &new_target) }.unwrap();
    let bridge = Bridge::build(&root.join("bridge"), Lowering::Hoisted, 3).unwrap();
    let bridge_pin = bridge.pin();
    let capsule_path = root.join("bridge.audramp");
    let capsule = bridge.publish_capsule(&capsule_path).unwrap();
    fs::write(
        root.join("device.txt"),
        format!("{rate},{primed},{frames},{cut}\n"),
    )
    .unwrap();
    for (dispatch, route) in [(Dispatch::Native, "native"), (Dispatch::Split, "split")] {
        let dir = root.join(route);
        fs::create_dir(&dir).unwrap();
        let source = saved(
            &old,
            Config {
                rate,
                block: 64,
                total: frames,
                dispatch,
            },
            cut,
            -0.002,
        );
        let target = saved(
            &new,
            Config {
                rate,
                block: 127,
                total: frames,
                dispatch,
            },
            cut,
            -0.002,
        );
        let (source_bytes, target_bytes) = (source.encode(), target.encode());
        let (source_hash, target_hash) = (sha256(&source_bytes), sha256(&target_bytes));
        let (source_path, target_path) = (
            dir.join("before.audinterpolation"),
            dir.join("after.audinterpolation"),
        );
        fs::write(&source_path, &source_bytes).unwrap();
        fs::write(&target_path, &target_bytes).unwrap();
        let pins = |recipe, target| Expected {
            recipe,
            target,
            bridge: Some(&capsule),
        };
        let old_pins = || pins(&source_hash, &old_target);
        let new_pins = || pins(&target_hash, &new_target);
        let plan_bytes = format!("musicalq-interpolation-migration 2\ndispatch {route}\nnative-block 64 127\nparameter 10 10\ndelay 0 0\nramp 10 10\n");
        let bad_bytes = plan_bytes.replace("64 127", "63 127");
        let plan_path = dir.join("good.audimigration");
        let bad_path = dir.join("bad.audimigration");
        fs::write(&plan_path, &plan_bytes).unwrap();
        fs::write(&bad_path, &bad_bytes).unwrap();
        let args = |label: &str, valid_plan: bool, target_pin: &str| {
            let p = if valid_plan { &plan_path } else { &bad_path };
            let hash = if valid_plan {
                sha256(plan_bytes.as_bytes())
            } else {
                sha256(bad_bytes.as_bytes())
            };
            [
                old_image.to_str().unwrap(),
                source_path.to_str().unwrap(),
                new_image.to_str().unwrap(),
                target_path.to_str().unwrap(),
                p.to_str().unwrap(),
                dir.join(format!("{label}.wav")).to_str().unwrap(),
                "--source-frame",
                &cut.to_string(),
                "--native-dir",
                dir.join(format!("{label}-native")).to_str().unwrap(),
                "--old-recipe-sha256",
                &source_hash,
                "--new-recipe-sha256",
                &target_hash,
                "--old-target-sha256",
                &old_target,
                "--new-target-sha256",
                target_pin,
                "--plan-sha256",
                &hash,
                "--old-bridge-capsule",
                capsule_path.to_str().unwrap(),
                "--old-bridge-sha256",
                &capsule,
                "--new-bridge-capsule",
                capsule_path.to_str().unwrap(),
                "--new-bridge-sha256",
                &capsule,
                "--json",
            ]
            .map(str::to_string)
        };
        let recovering = |label: &str, valid_plan: bool| {
            let mut options = args(label, valid_plan, &new_target).to_vec();
            options.push("--recover-device".into());
            options
        };
        let mut old_session = session(&old_pin, &source, &bridge, &bridge_pin);
        let prefix = render(&mut old_session, cut, 37);
        let saved =
            unsafe { Checkpoint::capture(&source_bytes, &old_session, old_pins()) }.unwrap();
        let migration_plan = Plan::parse(plan_bytes.as_bytes()).unwrap();
        let migrated = unsafe {
            interpolation_migration::migrate(&saved, &target_bytes, &migration_plan, new_pins())
        }
        .unwrap();
        let expected_digest = sha256(&migrated.encode());
        let mut next_session =
            unsafe { migrated.resume(new_pin.module(), Some((&bridge, &bridge_pin))) }.unwrap();
        let successor = render(&mut next_session, frames, 71);
        assert_ne!(&successor[..2], &prefix[prefix.len() - 2..]);
        let terminal =
            unsafe { Checkpoint::capture(&target_bytes, &next_session, new_pins()) }.unwrap();
        let terminal_digest = sha256(&terminal.encode());
        let mut expected = prefix.clone();
        expected.extend(&successor);
        fs::write(
            dir.join("expected.wav"),
            encode_wav_channels(&expected, 2, rate).unwrap(),
        )
        .unwrap();
        let report = run(&args("actual", true, &new_target), true)
            .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
        fs::write(dir.join("actual.json"), &report).unwrap();
        assert!(report.contains("\"status\":\"activated\""));
        assert!(report.contains(&format!(
            "\"migrated_checkpoint_sha256\":\"{expected_digest}\""
        )));
        assert!(report.contains(&format!(
            "\"terminal_checkpoint_sha256\":\"{terminal_digest}\""
        )));
        assert!(report.contains(&format!("\"submitted_frames\":{frames}")));
        assert!(report.contains("\"generation\":1"));
        assert!(report.contains(&format!("\"activation_frame\":{cut}")));
        assert!(!report.contains("\"first_replacement_release_end\":null"));
        matches_bytes(&dir.join("actual.wav"), &expected, rate);
        let mut continued = prefix;
        continued.extend(render(&mut old_session, frames, 43));
        let continued_terminal =
            unsafe { Checkpoint::capture(&source_bytes, &old_session, old_pins()) }.unwrap();
        let continued_digest = sha256(&continued_terminal.encode());
        fs::write(
            dir.join("continued.wav"),
            encode_wav_channels(&continued, 2, rate).unwrap(),
        )
        .unwrap();
        if dispatch == Dispatch::Native {
            for (label, valid, hash, stage) in [
                ("wrong-block", false, new_target.as_str(), "migration"),
                ("wrong-image", true, old_target.as_str(), "setup"),
            ] {
                let report = run(&args(label, valid, hash), true)
                    .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
                assert!(report.contains(&format!(
                    "\"status\":\"continued-source\",\"stage\":\"{stage}\""
                )));
                assert!(report.contains("\"first_replacement_release_end\":null"));
                assert!(report.contains("\"generation\":0"));
                assert!(report.contains("\"activation_frame\":null"));
                fs::write(dir.join(format!("{label}.json")), &report).unwrap();
                matches_bytes(&dir.join(format!("{label}.wav")), &continued, rate);
            }
            for (label, failed_at) in [("prefix-release", cut - 1), ("replacement-release", cut)] {
                let fault = Injection {
                    call: Call::Release,
                    target: failed_at as usize,
                    code: 0x88890004,
                };
                let (result, observed) =
                    inject(&[fault], || run(&args(label, true, &new_target), true));
                let error = result.err().unwrap();
                assert_eq!(observed.len(), 1);
                assert_eq!(observed[0].call, Call::Release);
                assert_eq!(error.device, observed[0].first as u64);
                assert_eq!(error.stage, "device");
                assert!(error.message.contains("88890004"));
                if failed_at < cut {
                    assert!(error.device < u64::from(cut));
                    assert_eq!(observed[0].end, cut as usize);
                    assert_eq!(error.activation_frame, None);
                } else {
                    assert_eq!(error.device, u64::from(cut));
                    assert_eq!(error.activation_frame, Some(cut as usize));
                }
                assert_eq!(error.first_replacement_release, None);
                assert!(!dir.join(format!("{label}.wav")).exists());
                fs::write(
                    dir.join(format!("{label}.txt")),
                    format!(
                        "{},{},{},{},{}\n",
                        error.device,
                        observed[0].first,
                        observed[0].end,
                        frame_field(error.activation_frame),
                        frame_field(error.first_replacement_release),
                    ),
                )
                .unwrap();
            }
        }
        let loss = |call, target| Injection {
            call,
            target: target as usize,
            code: 0x88890004,
        };
        let mut cases = vec![
            ("recover-prefix", loss(Call::Release, cut - 1), true),
            ("recover-replacement", loss(Call::Release, cut), true),
        ];
        if dispatch == Dispatch::Native {
            cases.extend([
                ("recover-before-cut", loss(Call::Padding, primed), true),
                (
                    "recover-after-cut",
                    Injection {
                        code: 0x88890026,
                        ..loss(Call::Release, cut + primed + 1)
                    },
                    true,
                ),
                ("recover-refusal", loss(Call::Release, cut), false),
            ]);
        }
        for (label, fault, valid) in cases {
            let (result, observations) = inject(&[fault], || run(&recovering(label, valid), true));
            let receipt =
                result.unwrap_or_else(|error| panic!("{label} {}: {}", error.stage, error.message));
            let [observation] = observations.as_slice() else {
                panic!("{label} did not observe exactly one fault")
            };
            assert!(receipt.contains("\"recovery\":{\"status\":\"resumed\""));
            assert!(receipt.contains(&format!("\"hresult\":\"0x{:08x}\"", fault.code)));
            for (key, expected) in [
                ("resume_frame", observation.first),
                ("rendered_frame_at_loss", observation.end),
                (
                    "cached_frames_confirmed",
                    observation.end - observation.first,
                ),
                ("reopened_rate", rate as usize),
                ("reopened_buffer_frames", primed as usize),
                ("submitted_frames", frames as usize),
            ] {
                assert!(
                    receipt.contains(&format!("\"{key}\":{expected}")),
                    "{label} missing {key} {expected}"
                );
            }
            if fault.target == cut as usize - 1 {
                assert!(observation.first < cut as usize && observation.end == cut as usize);
                assert!(primed as usize > observation.end - observation.first);
                assert!(receipt.contains(&format!(
                    "\"resumed_prime_frames\":{}",
                    observation.end - observation.first
                )));
            }
            if valid {
                assert!(receipt.contains(&format!("\"activation_frame\":{cut}")));
                assert!(receipt.contains(&format!(
                    "\"terminal_checkpoint_sha256\":\"{terminal_digest}\""
                )));
                assert!(receipt.contains(&format!(
                    "\"migrated_checkpoint_sha256\":\"{expected_digest}\""
                )));
                assert!(receipt.contains("\"generation\":1"));
                matches_bytes(&dir.join(format!("{label}.wav")), &expected, rate);
            } else {
                assert!(receipt.contains("\"status\":\"continued-source\",\"stage\":\"migration\""));
                assert!(receipt.contains(&format!(
                    "\"terminal_checkpoint_sha256\":\"{continued_digest}\""
                )));
                assert!(receipt.contains("\"activation_frame\":null"));
                assert!(receipt.contains("\"generation\":0"));
                matches_bytes(&dir.join(format!("{label}.wav")), &continued, rate);
            }
            fs::write(dir.join(format!("{label}.json")), receipt).unwrap();
        }
        if dispatch == Dispatch::Native {
            let invalid_release = loss(Call::Release, cut);
            let other = Injection {
                code: 0x88890010,
                ..invalid_release
            };
            let refused = [
                (
                    "recover-repeat",
                    vec![invalid_release, invalid_release],
                    cut,
                    Some("resume-failed"),
                    Some(cut),
                ),
                (
                    "recover-final-drain",
                    vec![loss(Call::Padding, frames)],
                    frames,
                    Some("final-drain-unconfirmed"),
                    Some(cut),
                ),
                (
                    "recover-stop",
                    vec![loss(Call::Stop, frames)],
                    frames,
                    Some("stop-failed-after-drain"),
                    Some(cut),
                ),
                ("recover-prime", vec![loss(Call::Release, 0)], 0, None, None),
                ("recover-other", vec![other], cut, None, Some(cut)),
            ];
            for (label, faults, confirmed, recovery, activation) in refused {
                let (result, observations) =
                    inject(&faults, || run(&recovering(label, true), true));
                let error = result.err().unwrap();
                assert_eq!(observations.len(), faults.len());
                assert_eq!(error.device, u64::from(confirmed));
                assert_eq!(
                    error.activation_frame,
                    activation.map(|frame| frame as usize)
                );
                if let Some(status) = recovery {
                    let record = error.device_recovery.as_ref().unwrap();
                    assert!(
                        record.contains(&format!("\"status\":\"{status}\"")),
                        "{label}: {record}"
                    );
                    if label == "recover-repeat" {
                        assert!(record.contains("\"cached_frames_confirmed\":0"));
                        assert!(record.contains("\"resumed_prime_frames\":null"));
                        assert_eq!(error.first_replacement_release, None);
                    }
                } else {
                    assert!(error.device_recovery.is_none());
                }
                assert!(!dir.join(format!("{label}.wav")).exists());
                fs::write(
                    dir.join(format!("{label}.txt")),
                    format!(
                        "{}\n{}\n{}\n{}\n{}\n",
                        error.device,
                        frame_field(error.activation_frame),
                        frame_field(error.first_replacement_release),
                        error.device_recovery.as_deref().unwrap_or("null"),
                        error.message,
                    ),
                )
                .unwrap();
            }
        }
        println!("HI010_DEVICE dispatch={route} rate={rate} prime={primed} cut={cut} frames={frames} pcm_words={} migrated={expected_digest} terminal={terminal_digest}", expected.len());
    }
}
