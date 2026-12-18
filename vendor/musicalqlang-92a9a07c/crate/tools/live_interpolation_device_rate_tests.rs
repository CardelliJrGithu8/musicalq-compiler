use super::super::tests::{fixture, matches_bytes, render, session};
use super::*;
use crate::{
    automation_store::Timeline,
    checkpoint_library::PinnedModule,
    interpolation_checkpoint_store::{Checkpoint, Expected},
    interpolation_session_store::Config,
    prepared_interpolation::{Lowering, Policy},
    streamed_interpolation::{Bridge, Dispatch},
    wasapi::tests::{inject, Call, Injection},
};
use musicalqlang::{
    backend::{Llvm, LlvmPerFrame},
    compile,
};
use std::path::PathBuf;

fn map_frame(frame: u32, a: u32, b: u32) -> u32 {
    let top = u64::from(frame) * u64::from(b);
    let bottom = u64::from(a);
    let (q, r) = (top / bottom, top % bottom);
    (q + u64::from(2 * r > bottom || (2 * r == bottom && q % 2 == 1))) as u32
}

fn saved(source: &str, config: Config, old_rate: u32, cut: u32) -> Recipe {
    let program = compile(source, None).unwrap();
    let frame = |f| map_frame(f, old_rate, config.rate);
    let duration = |d| (d * f64::from(config.rate) / f64::from(old_rate)) as f32;
    let targets = [
        (0, 0.0005f32),
        (cut - 19, 0.002),
        (cut, 0.001),
        (cut + 115, -0.003),
    ]
    .map(|(turn, value)| (frame(turn), 10, value.to_bits()));
    let durations = [(cut - 19, 701.0), (cut, 511.5)]
        .map(|(turn, value)| (frame(turn), 10, duration(value).to_bits()));
    Recipe::capture(
        source.into(),
        Timeline::capture(&program, &targets).unwrap().encode(),
        Some(Timeline::capture(&program, &durations).unwrap().encode()),
        None,
        None,
        config,
        vec![Policy {
            id: 10,
            duration_frames: frame(10_000),
        }],
    )
    .unwrap()
}

#[test]
#[ignore = "requires a working Windows default stereo endpoint"]
fn real_wasapi_client_rate_reopen_preserves_migrated_state_and_drained_audio() {
    let root = PathBuf::from(std::env::var_os("MQ_HI010_RATE_EVIDENCE").unwrap());
    let native_mix = Device::open().unwrap().mix_rate;
    fs::write(root.join("mix-rate.txt"), format!("{native_mix}\n")).unwrap();
    let old_dir = root.join("old");
    let new_dir = root.join("new");
    let old = fixture(&old_dir, 5, "tap(history,3.0)", "level*0.25", &Llvm, 3);
    let new = fixture(
        &new_dir,
        11,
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
    for (a, b, total, cut, dispatch, name) in [
        (48000, 96000, 4800, 1857, Dispatch::Native, "up-native"),
        (96000, 48000, 9600, 4515, Dispatch::Split, "down-split"),
        (44100, 48000, 4410, 1871, Dispatch::Native, "fraction-up"),
        (48000, 44100, 4800, 2101, Dispatch::Split, "fraction-down"),
    ] {
        let end = map_frame(total, a, b);
        let target_start = map_frame(cut, a, b);
        let dir = root.join(name);
        fs::create_dir(&dir).unwrap();
        let before = saved(
            &old,
            Config {
                rate: a,
                block: 64,
                total,
                dispatch,
            },
            a,
            cut,
        );
        let after = saved(
            &new,
            Config {
                rate: b,
                block: 127,
                total: end,
                dispatch,
            },
            a,
            cut,
        );
        let (old_bytes, new_bytes) = (before.encode(), after.encode());
        let (old_hash, new_hash) = (sha256(&old_bytes), sha256(&new_bytes));
        let old_recipe = dir.join("before.audinterpolation");
        let new_recipe = dir.join("after.audinterpolation");
        fs::write(&old_recipe, &old_bytes).unwrap();
        fs::write(&new_recipe, &new_bytes).unwrap();
        let old_pins = || Expected {
            recipe: &old_hash,
            target: &old_target,
            bridge: Some(&capsule),
        };
        let new_pins = || Expected {
            recipe: &new_hash,
            target: &new_target,
            bridge: Some(&capsule),
        };
        let route = if dispatch == Dispatch::Native {
            "native"
        } else {
            "split"
        };
        let plan_text = format!("musicalq-interpolation-migration 3\ndispatch {route}\nsample-rate {a} {b}\nnative-block 64 127\nparameter 10 10\nresample-delay-linear 0 0\nramp 10 10\n");
        let plan = Plan::parse(plan_text.as_bytes()).unwrap();
        let plan_path = dir.join("good.audimigration");
        fs::write(&plan_path, &plan_text).unwrap();
        let wrong_rate = dir.join("wrong-rate.audimigration");
        let wrong_block = dir.join("wrong-block.audimigration");
        fs::write(
            &wrong_rate,
            plan_text.replace(&format!("{a} {b}"), &format!("{b} {a}")),
        )
        .unwrap();
        fs::write(&wrong_block, plan_text.replace("64 127", "63 127")).unwrap();
        let args = |label: &str, path: &Path| {
            [
                old_image.to_str().unwrap(),
                old_recipe.to_str().unwrap(),
                new_image.to_str().unwrap(),
                new_recipe.to_str().unwrap(),
                path.to_str().unwrap(),
                dir.join(label).to_str().unwrap(),
                "--source-frame",
                &cut.to_string(),
                "--native-dir",
                dir.join(format!("{label}-native")).to_str().unwrap(),
                "--old-recipe-sha256",
                &old_hash,
                "--new-recipe-sha256",
                &new_hash,
                "--old-target-sha256",
                &old_target,
                "--new-target-sha256",
                &new_target,
                "--old-bridge-capsule",
                capsule_path.to_str().unwrap(),
                "--old-bridge-sha256",
                &capsule,
                "--new-bridge-capsule",
                capsule_path.to_str().unwrap(),
                "--new-bridge-sha256",
                &capsule,
                "--plan-sha256",
                &sha256(&fs::read(path).unwrap()),
                "--json",
            ]
            .map(str::to_string)
        };
        let recovering = |label: &str, path: &Path| {
            let mut options = args(label, path).to_vec();
            options.push("--recover-rate-change".into());
            options
        };
        let mut original = session(&old_pin, &before, &bridge, &bridge_pin);
        let prefix = render(&mut original, cut, 37);
        let saved = unsafe { Checkpoint::capture(&old_bytes, &original, old_pins()) }.unwrap();
        let migrated =
            unsafe { interpolation_migration::migrate(&saved, &new_bytes, &plan, new_pins()) }
                .unwrap();
        assert_eq!(migrated.frame(), target_start);
        let mut successor =
            unsafe { migrated.resume(new_pin.module(), Some((&bridge, &bridge_pin))) }.unwrap();
        let suffix = render(&mut successor, end, 71);
        let terminal = unsafe { Checkpoint::capture(&new_bytes, &successor, new_pins()) }.unwrap();
        for (label, checkpoint) in [
            ("source", &saved),
            ("migrated", &migrated),
            ("terminal", &terminal),
        ] {
            fs::write(
                dir.join(format!("{label}.audicheckpoint")),
                checkpoint.encode(),
            )
            .unwrap();
        }
        fs::write(
            dir.join("expected-source.wav"),
            encode_wav_channels(&prefix, 2, a).unwrap(),
        )
        .unwrap();
        fs::write(
            dir.join("expected-destination.wav"),
            encode_wav_channels(&suffix, 2, b).unwrap(),
        )
        .unwrap();
        let output = run(&args("actual", &plan_path), true)
            .unwrap_or_else(|error| panic!("{name} {}: {}", error.stage, error.message));
        for (key, hash) in [
            ("source_checkpoint_sha256", sha256(&saved.encode())),
            ("migrated_checkpoint_sha256", sha256(&migrated.encode())),
            ("terminal_checkpoint_sha256", sha256(&terminal.encode())),
        ] {
            assert!(output.contains(&format!("\"{key}\":\"{hash}\"")));
        }
        assert!(output.contains(&format!(
            "\"source\":{{\"client_rate\":{a},\"endpoint_mix_rate\":{native_mix}"
        )));
        assert!(output.contains(&format!(
            "\"destination\":{{\"client_rate\":{b},\"endpoint_mix_rate\":{native_mix}"
        )));
        assert!(output.contains(&format!(
            "\"transport_start\":{target_start},\"transport_end\":{end}"
        )));
        assert!(output.contains(&format!("\"submitted_frames\":{}", end - target_start)));
        assert_eq!(output.matches("\"drained_and_closed\":true").count(), 2);
        matches_bytes(&dir.join("actual/source.wav"), &prefix, a);
        matches_bytes(&dir.join("actual/destination.wav"), &suffix, b);
        fs::write(dir.join("actual.json"), &output).unwrap();
        let inject_at = |call, frame: u32, code| Injection {
            call,
            target: frame as usize,
            code,
        };
        let mut cases = vec![(
            "recover-release",
            inject_at(Call::Release, cut - 1, 0x88890004),
            true,
        )];
        if name == "up-native" {
            let prime = Device::open_at_rate(a).unwrap().capacity;
            cases.push((
                "recover-padding",
                inject_at(Call::Padding, prime, 0x88890026),
                false,
            ));
        }
        for (label, fault, needs_replay) in cases {
            let (result, observations) =
                inject(&[fault], || run(&recovering(label, &plan_path), true));
            let receipt = result.unwrap_or_else(|error| {
                panic!("{name}/{label} {}: {}", error.stage, error.message)
            });
            let [observation] = observations.as_slice() else {
                panic!("{name}/{label} missing fault")
            };
            let confirmed = observation.first as u32;
            assert!(0 < confirmed && confirmed < cut);
            let reached = observation.end as u32;
            assert_eq!(needs_replay, reached > confirmed);
            let replayed = if needs_replay { confirmed } else { 0 };
            for (key, value) in [
                ("confirmed_source_frame", confirmed),
                ("rendered_source_frame", reached),
                ("replayed_source_frames", replayed),
            ] {
                assert!(
                    receipt.contains(&format!("\"{key}\":{value}")),
                    "{label} missing {key} {value}"
                );
            }
            assert!(receipt.contains(&format!("\"hresult\":\"0x{:08x}\"", fault.code)));
            assert_eq!(receipt.matches("\"drained_and_closed\":true").count(), 1);
            assert!(receipt.contains("\"drained_and_closed\":false"));
            assert!(receipt.contains("\"generation\":1"));
            let mut independent = session(&old_pin, &before, &bridge, &bridge_pin);
            let accepted = render(&mut independent, confirmed, 41);
            let confirmed_checkpoint =
                unsafe { Checkpoint::capture(&old_bytes, &independent, old_pins()) }.unwrap();
            let converted = unsafe {
                interpolation_migration::migrate(
                    &confirmed_checkpoint,
                    &new_bytes,
                    &plan,
                    new_pins(),
                )
            }
            .unwrap();
            assert_eq!(converted.frame(), map_frame(confirmed, a, b));
            let mut replacement =
                unsafe { converted.resume(new_pin.module(), Some((&bridge, &bridge_pin))) }
                    .unwrap();
            let replacement_pcm = render(&mut replacement, end, 89);
            let final_checkpoint =
                unsafe { Checkpoint::capture(&new_bytes, &replacement, new_pins()) }.unwrap();
            matches_bytes(&dir.join(format!("{label}/source.wav")), &accepted, a);
            matches_bytes(
                &dir.join(format!("{label}/destination.wav")),
                &replacement_pcm,
                b,
            );
            for (key, checkpoint) in [
                ("source", confirmed_checkpoint),
                ("migrated", converted),
                ("terminal", final_checkpoint),
            ] {
                let bytes = checkpoint.encode();
                assert!(receipt.contains(&format!(
                    "\"{key}_checkpoint_sha256\":\"{}\"",
                    sha256(&bytes)
                )));
                fs::write(dir.join(format!("{label}-{key}.audicheckpoint")), bytes).unwrap();
            }
            fs::write(
                dir.join(format!("{label}-expected-source.wav")),
                encode_wav_channels(&accepted, 2, a).unwrap(),
            )
            .unwrap();
            fs::write(
                dir.join(format!("{label}-expected-destination.wav")),
                encode_wav_channels(&replacement_pcm, 2, b).unwrap(),
            )
            .unwrap();
            fs::write(dir.join(format!("{label}.json")), &receipt).unwrap();
            println!("HI010_RATE_LOSS case={name}/{label} source={a} destination={b} confirmed={confirmed} rendered={reached} replayed={replayed} exact_pcm_words={}", accepted.len() + replacement_pcm.len());
        }
        if name == "up-native" {
            let endpoint = || Endpoint {
                recipe_bytes: &old_bytes,
                pins: old_pins(),
                target: &old_pin,
                bridge: Some((&bridge, &bridge_pin)),
            };
            let mut scratch = Scratch {
                left: vec![0.0; 64],
                right: vec![0.0; 64],
                input: vec![0.0; 64],
            };
            let mut mark = Confirmations::new(cut).ok().unwrap();
            mark.mark(cut as usize);
            let mut tampered = prefix.clone();
            tampered[1] = f32::from_bits(tampered[1].to_bits() ^ 1);
            assert!(
                replay_confirmed(endpoint(), 8192, 64, cut, &mut scratch, &mark, &tampered)
                    .err()
                    .unwrap()
                    .contains("PCM replay differs")
            );
            let missing = Confirmations::new(cut).ok().unwrap();
            assert!(
                replay_confirmed(endpoint(), 8192, 64, cut, &mut scratch, &missing, &prefix)
                    .err()
                    .unwrap()
                    .contains("did not reach")
            );
            let lose_source = inject_at(Call::Release, cut - 1, 0x88890004);
            for (label, faults, path, stage, entered) in [
                (
                    "recover-before-start",
                    vec![inject_at(Call::Release, 0, 0x88890004)],
                    &plan_path,
                    "source-device",
                    false,
                ),
                (
                    "recover-final-source-drain",
                    vec![inject_at(Call::Padding, cut, 0x88890004)],
                    &plan_path,
                    "source-device",
                    false,
                ),
                (
                    "recover-other-hresult",
                    vec![inject_at(Call::Release, cut - 1, 0x88890010)],
                    &plan_path,
                    "source-device",
                    false,
                ),
                (
                    "recover-wrong-block",
                    vec![lose_source],
                    &wrong_block,
                    "migration",
                    true,
                ),
                (
                    "recover-repeat",
                    vec![lose_source, inject_at(Call::Release, 0, 0x88890026)],
                    &plan_path,
                    "destination-device",
                    true,
                ),
            ] {
                let (result, observed) = inject(&faults, || run(&recovering(label, path), true));
                let error = result.err().unwrap();
                assert_eq!(error.stage, stage);
                assert_eq!(observed.len(), faults.len());
                let record = error.rate_handoff.unwrap();
                assert_eq!(record.contains("\"recovery\":{"), entered);
                if label == "recover-repeat" {
                    assert_eq!(error.device, 0);
                    assert_eq!(
                        error.transport,
                        u64::from(map_frame(observed[0].first as u32, a, b))
                    );
                    assert!(record.contains("\"destination_client_opened\":true"));
                } else {
                    assert!(record.contains("\"destination_client_opened\":false"));
                }
                assert!(!dir.join(label).exists());
                fs::write(dir.join(format!("{label}-error.json")), record).unwrap();
            }
            let wrong = run(&args("bad-rate", &wrong_rate), true).err().unwrap();
            assert_eq!(
                (wrong.stage, wrong.device, wrong.transport),
                ("binding", 0, 0)
            );
            assert!(wrong.rate_handoff.is_none());
            assert!(!dir.join("bad-rate").exists());
            let wrong = run(&args("bad-block", &wrong_block), true).err().unwrap();
            assert_eq!(
                (wrong.stage, wrong.device, wrong.transport),
                ("migration", u64::from(cut), u64::from(cut))
            );
            assert!(wrong.rate_handoff.as_deref().unwrap().contains(
                "\"source_drained_and_closed\":true,\"destination_client_opened\":false"
            ));
            assert!(!dir.join("bad-block").exists());
            fs::write(dir.join("bad-block.json"), wrong.rate_handoff.unwrap()).unwrap();
            let abort = |call, at, code| Injection {
                call,
                target: at as usize,
                code,
            };
            for (label, faults, stage, closed) in [
                (
                    "source-release",
                    vec![abort(Call::Release, cut - 1, 0x88890004)],
                    "source-device",
                    false,
                ),
                (
                    "source-stop",
                    vec![abort(Call::Stop, cut, 0x88890004)],
                    "source-device",
                    false,
                ),
                (
                    "destination-release",
                    vec![
                        abort(Call::Stop, cut, 0),
                        abort(Call::Release, 0, 0x88890004),
                    ],
                    "destination-device",
                    true,
                ),
            ] {
                let (result, observed) = inject(&faults, || run(&args(label, &plan_path), true));
                let fault = result.err().unwrap();
                assert_eq!(fault.stage, stage);
                assert_eq!(observed.len(), faults.len());
                let data = fault.rate_handoff.unwrap();
                assert!(data.contains(&format!(
                    "\"source_drained_and_closed\":{closed},\"destination_client_opened\":{closed}"
                )));
                if closed {
                    assert_eq!(
                        (fault.device, fault.transport),
                        (0, u64::from(target_start))
                    );
                } else if label == "source-stop" {
                    assert_eq!(fault.device, u64::from(cut));
                } else {
                    assert_eq!(fault.device, observed[0].first as u64);
                    assert!(fault.device < u64::from(cut));
                }
                assert!(!dir.join(label).exists());
                fs::write(dir.join(format!("{label}.json")), data).unwrap();
            }
        }
        println!("HI010_RATE_DEVICE case={name} source={a} destination={b} cut={cut} resumed={target_start} end={end} exact_pcm_words={}", prefix.len() + suffix.len());
    }
}
