use super::*;
use crate::{
    automation_store::Timeline,
    checkpoint_library::PinnedModule,
    interpolation_checkpoint_store::{Checkpoint, Expected},
    interpolation_session::Session,
    interpolation_session_store::Config,
    prepared_interpolation::{Lowering, Policy},
    streamed_interpolation::{Bridge, Dispatch},
    wasapi::tests::{inject, Call, Injection},
};
use musicalqlang::{
    backend::{Backend, Llvm, LlvmPerFrame},
    compile,
};
use std::path::PathBuf;

struct Fixture {
    root: PathBuf,
    rate: u32,
    channels: u16,
    cut: u32,
    total: u32,
    target: String,
    recipe: String,
    capsule: String,
    terminal: String,
    full: Vec<f32>,
    expected: Vec<f32>,
}

impl Fixture {
    fn build(
        root: PathBuf,
        rate: u32,
        channels: u16,
        cut: u32,
        total: u32,
        dispatch: Dispatch,
    ) -> Self {
        fs::create_dir_all(&root).unwrap();
        let (input, stored, right_decl, right_process) = if channels == 1 {
            ("input x:sample;", "level+x", "", "")
        } else {
            ("", "level", "output right:sample;", "right=level*0.25;")
        };
        let source = format!("processor Resume {{ {input} param level:f32=0.0 id 10; delay history:sample[5]; state count:i32=0; output left:sample; {right_decl} process {{ left=tap(history,3.0)+to_f32(count & 7)*0.0001220703125; {right_process} history<-{stored}; count<-count+1; }} }}");
        fs::write(root.join("source.aud"), &source).unwrap();
        let program = compile(&source, None).unwrap();
        let image_dir = root.join("dsp");
        Llvm.build(&program, &image_dir, "target", 3, true).unwrap();
        let image_path = image_dir.join("target.dll");
        let target = sha256(&fs::read(&image_path).unwrap());
        let image = unsafe { PinnedModule::load_exact(&image_path, &target) }.unwrap();
        let bridge = Bridge::build(&root.join("factory"), Lowering::Hoisted, 3).unwrap();
        let bridge_pin = bridge.pin();
        let capsule = bridge
            .publish_capsule(&root.join("bridge.audramp"))
            .unwrap();
        let targets = [
            (0, 0.001f32),
            (cut - 7, 0.003),
            (cut, -0.002),
            (cut, 0.002),
            (cut + 11, 0.0),
        ]
        .map(|(frame, value)| (frame, 10, value.to_bits()));
        let durations = [(cut - 7, 701.0f32), (cut, 4.0), (cut, 511.5)]
            .map(|(frame, value)| (frame, 10, value.to_bits()));
        let config = Config {
            rate,
            block: 64,
            total,
            dispatch,
        };
        let recipe = Recipe::capture(
            source,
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
        .unwrap();
        let bytes = recipe.encode();
        let recipe_hash = sha256(&bytes);
        fs::write(root.join("recipe.audinterpolation"), &bytes).unwrap();
        let pins = || Expected {
            recipe: &recipe_hash,
            target: &target,
            bridge: Some(&capsule),
        };
        let mut reference = Session::prepare(
            image.module(),
            recipe.program(),
            Some((&bridge, &bridge_pin)),
            recipe.policies(),
            config.stream(),
            recipe.preset(),
            recipe.targets(),
            recipe.durations(),
            total,
        )
        .unwrap();
        let zero = unsafe { Checkpoint::capture(&bytes, &reference, pins()) }.unwrap();
        fs::write(root.join("first.audicheckpoint"), zero.encode()).unwrap();
        let prefix = render_reference(&mut reference, cut, channels);
        let saved = unsafe { Checkpoint::capture(&bytes, &reference, pins()) }.unwrap();
        let words = saved.native_words();
        assert_eq!(words.ramps.len(), 1);
        assert_eq!(words.ramps[0][8], 7, "cut retains active ramp progress");
        assert!(words.target[program.ring_word(0)..]
            .iter()
            .any(|&word| word != 0));
        fs::write(root.join("saved.audicheckpoint"), saved.encode()).unwrap();
        let expected = render_reference(&mut reference, total, channels);
        assert!(expected.iter().any(|&sample| sample != 0.0));
        let last = unsafe { Checkpoint::capture(&bytes, &reference, pins()) }
            .unwrap()
            .encode();
        let terminal = sha256(&last);
        fs::write(root.join("last.audicheckpoint"), last).unwrap();
        let full: Vec<_> = prefix.into_iter().chain(expected.iter().copied()).collect();
        fs::write(
            root.join("expected-full.wav"),
            encode_wav_channels(&full, channels, rate).unwrap(),
        )
        .unwrap();
        fs::write(
            root.join("expected-suffix.wav"),
            encode_wav_channels(&expected, channels, rate).unwrap(),
        )
        .unwrap();
        Self {
            root,
            rate,
            channels,
            cut,
            total,
            target,
            recipe: recipe_hash,
            capsule,
            terminal,
            full,
            expected,
        }
    }

    fn request(&self, label: &str, checkpoint: &str, callback: &str) -> Vec<String> {
        let image = self.root.join("dsp/target.dll");
        let capsule = self.root.join("bridge.audramp");
        let checkpoint = self.root.join(format!("{checkpoint}.audicheckpoint"));
        let wav = self.root.join(format!("{label}.wav"));
        let native = self.root.join(format!("{label}-native"));
        [
            image.to_str().unwrap(),
            checkpoint.to_str().unwrap(),
            wav.to_str().unwrap(),
            "--native-dir",
            native.to_str().unwrap(),
            "--target-sha256",
            &self.target,
            "--recipe-sha256",
            &self.recipe,
            "--checkpoint-sha256",
            &sha256(&fs::read(&checkpoint).unwrap()),
            "--bridge-capsule",
            capsule.to_str().unwrap(),
            "--bridge-sha256",
            &self.capsule,
            "--callback-block",
            callback,
            "--queue-capacity",
            "5",
            "--json",
        ]
        .map(str::to_string)
        .to_vec()
    }

    fn matches_receipt(
        &self,
        label: &str,
        receipt: &str,
        initial: u64,
        start: u32,
        expected: &[f32],
    ) {
        assert!(
            receipt.contains("\"prefix_frames_executed\":0")
                && receipt.contains("\"generation\":0")
        );
        assert!(receipt.contains(&format!(
            "\"imported_frame\":{start},\"device_start\":\"{initial}\""
        )));
        assert!(receipt.contains(&format!(
            "\"device_frame\":\"{}\",\"transport_frame\":{}",
            initial + u64::from(self.total - start),
            self.total
        )));
        assert!(receipt.contains(&format!(
            "\"terminal_checkpoint_sha256\":\"{}\"",
            self.terminal
        )));
        assert_eq!(
            fs::read(self.root.join(format!("{label}.wav"))).unwrap(),
            encode_wav_channels(expected, self.channels, self.rate).unwrap()
        );
        fs::write(self.root.join(format!("{label}.json")), receipt).unwrap();
    }
}

fn render_reference(session: &mut Session<'_>, end: u32, channels: u16) -> Vec<f32> {
    let mut words = Vec::new();
    let (input, mut left, mut right) = ([0.0; 37], [0.0; 37], [0.0; 37]);
    while session.position() < u64::from(end) {
        let n = (u64::from(end) - session.position()).min(37) as usize;
        if channels == 1 {
            session
                .process(&[&input[..n]], &mut [&mut left[..n]])
                .unwrap();
            words.extend_from_slice(&left[..n]);
        } else {
            session
                .process(&[], &mut [&mut left[..n], &mut right[..n]])
                .unwrap();
            words.extend(
                left[..n]
                    .iter()
                    .zip(&right[..n])
                    .flat_map(|(&a, &b)| [a, b]),
            );
        }
    }
    words
}

fn option(args: &mut [String], flag: &str, value: &str) {
    let next = args.iter().position(|item| item == flag).unwrap() + 1;
    args[next] = value.into();
}

fn seek_request(f: &Fixture, case: &str, from: u32, to: u32, anchor: bool) -> Vec<String> {
    let mut args = vec![
        f.root.join("dsp/target.dll").to_string_lossy().into_owned(),
        f.root
            .join("recipe.audinterpolation")
            .to_string_lossy()
            .into_owned(),
        f.root
            .join(format!("{case}.wav"))
            .to_string_lossy()
            .into_owned(),
        "--native-dir".into(),
        f.root
            .join(format!("{case}-native"))
            .to_string_lossy()
            .into_owned(),
        "--recipe-sha256".into(),
        f.recipe.clone(),
        "--target-sha256".into(),
        f.target.clone(),
        "--bridge-capsule".into(),
        f.root.join("bridge.audramp").to_string_lossy().into_owned(),
        "--bridge-sha256".into(),
        f.capsule.clone(),
        "--source-frame".into(),
        from.to_string(),
        "--destination-frame".into(),
        to.to_string(),
        "--callback-block".into(),
        "11".into(),
        "--json".into(),
    ];
    if anchor {
        let path = f.root.join("saved.audicheckpoint");
        args.extend([
            "--anchor".into(),
            path.to_string_lossy().into_owned(),
            "--anchor-sha256".into(),
            sha256(&fs::read(path).unwrap()),
        ]);
    }
    args
}

#[test]
fn arbitrary_live_seek_preserves_pcm_and_uses_exact_replay_inputs() {
    use crate::live_interpolation::handoff::{CommitError, Endpoint, SeekInput};

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/tmp")
        .join(format!("hi010-seek-{}-{stamp}", std::process::id()));
    let mut words = 0;
    for (label, dispatch) in [("native", Dispatch::Native), ("split", Dispatch::Split)] {
        let f = Fixture::build(root.join(label), 48000, 1, 17, 743, dispatch);
        for (case, from, to, anchor) in [
            ("forward", 3, 21, true),
            ("backward", 47, 17, true),
            ("to-zero", 31, 0, false),
            ("to-end", 9, f.total, false),
            ("empty", 0, f.total, false),
        ] {
            let args = seek_request(&f, case, from, to, anchor);
            fs::write(f.root.join(format!("{case}-argv.txt")), args.join("\n")).unwrap();
            let receipt = crate::handoff_cli::seek::run(&args, false, true)
                .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
            let expected: Vec<_> = f.full[..from as usize]
                .iter()
                .chain(&f.full[to as usize..])
                .copied()
                .collect();
            assert_eq!(
                fs::read(f.root.join(format!("{case}.wav"))).unwrap(),
                encode_wav_channels(&expected, 1, f.rate).unwrap()
            );
            let replayed = to - if anchor { f.cut } else { 0 };
            assert!(receipt.contains(&format!("\"replayed_frames\":{replayed},\"activation_device_frame\":\"{from}\",\"device_frame\":\"{}\",\"transport_frame\":{},\"generation\":1", expected.len(), f.total)));
            assert!(receipt.contains(&format!(
                "\"terminal_checkpoint_sha256\":\"{}\"",
                f.terminal
            )));
            if case == "forward" {
                assert!(receipt.contains("\"source_pending_canceled\":7"));
            }
            fs::write(f.root.join(format!("{case}.json")), receipt).unwrap();
            words += expected.len();
        }
        for (case, to, wrong_hash, stage) in [
            ("late-anchor", 16, false, "checkpoint"),
            ("changed-anchor", 17, true, "binding"),
        ] {
            let mut args = seek_request(&f, case, 0, to, true);
            if wrong_hash {
                option(&mut args, "--anchor-sha256", &"0".repeat(64));
            }
            let error = crate::handoff_cli::seek::run(&args, false, true)
                .err()
                .unwrap();
            assert_eq!(error.stage, stage);
            assert!(!f.root.join(format!("{case}.wav")).exists());
            assert!(!f.root.join(format!("{case}-native")).exists());
            fs::write(
                f.root.join(format!("{case}.txt")),
                format!("{}: {}", error.stage, error.message),
            )
            .unwrap();
        }

        let bytes = fs::read(f.root.join("recipe.audinterpolation")).unwrap();
        let recipe = Recipe::parse(&bytes).unwrap();
        let image =
            unsafe { PinnedModule::load_exact(&f.root.join("dsp/target.dll"), &f.target) }.unwrap();
        let bridge = unsafe {
            Bridge::load_capsule(
                &f.root.join("bridge.audramp"),
                &f.capsule,
                &f.root.join("exact-native"),
            )
        }
        .unwrap();
        let bridge_pin = bridge.pin();
        let endpoint = Endpoint {
            recipe_bytes: &bytes,
            pins: Expected {
                recipe: &f.recipe,
                target: &f.target,
                bridge: Some(&f.capsule),
            },
            target: &image,
            bridge: Some((&bridge, &bridge_pin)),
        };
        let saved = Checkpoint::load(&f.root.join("saved.audicheckpoint"), endpoint.pins).unwrap();
        let (mut producer, mut live) = BoundLive::resume(endpoint, &saved, 83, 16).unwrap();
        let (_, mut foreign) = BoundLive::resume(endpoint, &saved, 83, 16).unwrap();
        producer
            .publish(0, &recipe_updates(&recipe, u64::from(f.cut)))
            .unwrap();
        let source_clock = live.clock();
        let source_bytes = live.capture().unwrap().encode();
        let input = [0.25, -0.125, 0.0625, -0.5];
        let end = f.cut + input.len() as u32;
        let input_planes = [input.as_slice()];
        assert!(live
            .prepare_seek(end, Some(&saved), SeekInput::Planar(&[]), 16)
            .err()
            .unwrap()
            .contains("exactly cover"));
        assert_eq!(live.clock(), source_clock);
        assert_eq!(live.capture().unwrap().encode(), source_bytes);
        assert_eq!(producer.queued_approx(), 5);
        let mut pending = Some(
            live.prepare_seek(end, Some(&saved), SeekInput::Planar(&input_planes), 16)
                .unwrap(),
        );
        assert_eq!(
            foreign.commit_handoff(&mut pending).err(),
            Some(CommitError::ForeignOwner)
        );
        live.set_playing(false).unwrap();
        live.set_playing(true).unwrap();
        assert_eq!(live.clock(), source_clock);
        assert_eq!(
            live.commit_handoff(&mut pending).err(),
            Some(CommitError::StaleBoundary)
        );
        assert!(pending.is_some());
        assert_eq!(live.capture().unwrap().encode(), source_bytes);
        drop(pending.take());

        live.set_playing(false).unwrap();
        let mut paused = [f32::NAN; 3];
        live.process_at(83, &[&[0.0; 3]], &mut [&mut paused])
            .unwrap();
        assert_eq!(paused.map(f32::to_bits), [0; 3]);
        let mut pending = Some(
            live.prepare_seek(end, Some(&saved), SeekInput::Planar(&input_planes), 16)
                .unwrap(),
        );
        accounting::begin();
        let activated = live.commit_handoff(&mut pending);
        assert_eq!(accounting::end(), (0, 0));
        let activated = activated.unwrap();
        assert_eq!(activated.canceled_visible, 5);
        assert_eq!(activated.destination.device_frame, 86);
        assert_eq!(activated.destination.transport_frame, u64::from(end));
        assert!(!activated.destination.playing);
        assert_eq!(activated.destination.generation, 1);
        assert_eq!(
            producer.publish(0, &recipe_updates(&recipe, u64::from(f.cut))),
            Err(crate::live_interpolation::PublishError::Disconnected)
        );
        drop(activated.retired);
        drop(activated.producer);
        let mut reference =
            unsafe { saved.resume(image.module(), Some((&bridge, &bridge_pin))) }.unwrap();
        reference
            .process(&[&input[..1]], &mut [&mut [0.0; 1]])
            .unwrap();
        reference
            .process(&[&input[1..]], &mut [&mut [0.0; 3]])
            .unwrap();
        let checkpoint = unsafe { Checkpoint::capture(&bytes, &reference, endpoint.pins) }
            .unwrap()
            .encode();
        assert_eq!(live.capture().unwrap().encode(), checkpoint);
        assert_eq!(activated.checkpoint_sha256, sha256(&checkpoint));
        fs::write(f.root.join("recorded-seek.audicheckpoint"), checkpoint).unwrap();
        live.set_playing(true).unwrap();
        let (mut actual, mut expected) = ([0.0; 5], [0.0; 5]);
        live.process_at(86, &[&[0.0; 5]], &mut [&mut actual])
            .unwrap();
        reference
            .process(&[&[0.0; 5]], &mut [&mut expected])
            .unwrap();
        assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
        assert_ne!(
            actual.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            f.full[end as usize..end as usize + 5]
                .iter()
                .map(|x| x.to_bits())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            live.capture().unwrap().encode(),
            unsafe { Checkpoint::capture(&bytes, &reference, endpoint.pins) }
                .unwrap()
                .encode()
        );
        fs::write(
            f.root.join("recorded-seek.wav"),
            encode_wav_channels(&actual, 1, f.rate).unwrap(),
        )
        .unwrap();
        words += actual.len();
        let (_, near_end) = BoundLive::resume(
            endpoint,
            &Checkpoint::load(&f.root.join("last.audicheckpoint"), endpoint.pins).unwrap(),
            u64::MAX,
            16,
        )
        .unwrap();
        assert!(near_end
            .prepare_seek(0, None, SeekInput::Silence, 16)
            .err()
            .unwrap()
            .contains("overflow"));
    }
    println!(
        "HI010_SEEK_HEADLESS runs=10 exact_input_cases=2 words={words} evidence={}",
        root.display()
    );
}

#[test]
fn saved_checkpoint_resumes_live_headlessly_without_a_dsp_prefix() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/tmp")
        .join(format!("hi010-resume-{}-{stamp}", std::process::id()));
    for (label, dispatch) in [("native", Dispatch::Native), ("split", Dispatch::Split)] {
        let f = Fixture::build(root.join(label), 48000, 1, 17, 743, dispatch);
        for (case, checkpoint, initial, frame, block) in [
            ("saved-1", "saved", 900, f.cut, "1"),
            ("saved-13", "saved", 900, f.cut, "13"),
            ("first", "first", 12, 0, "29"),
            ("last", "last", u64::MAX, f.total, "17"),
        ] {
            let mut args = f.request(case, checkpoint, block);
            if frame == 0 {
                option(&mut args, "--queue-capacity", "16");
            }
            args.extend(["--device-frame".into(), initial.to_string()]);
            fs::write(f.root.join(format!("{case}-argv.txt")), args.join("\n")).unwrap();
            let receipt = crate::handoff_cli::resume::run(&args, false, true)
                .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
            let expected = if case == "first" {
                f.full.as_slice()
            } else if frame == f.total {
                &[]
            } else {
                f.expected.as_slice()
            };
            f.matches_receipt(case, &receipt, initial, frame, expected);
            if checkpoint == "saved" {
                assert!(receipt.contains("\"packets\":5"));
            }
        }
        let dense = f.request("short-queue", "first", "29");
        let error = crate::handoff_cli::resume::run(&dense, false, true)
            .err()
            .unwrap();
        assert_eq!(error.stage, "processing");
        assert!(!f.root.join("short-queue.wav").exists());
        for (case, flag, value, stage) in [
            (
                "wrong-checkpoint",
                "--checkpoint-sha256",
                "0".repeat(64),
                "binding",
            ),
            (
                "wrong-recipe",
                "--recipe-sha256",
                "0".repeat(64),
                "checkpoint",
            ),
            (
                "wrong-capsule",
                "--bridge-sha256",
                "0".repeat(64),
                "checkpoint",
            ),
            (
                "wrong-target",
                "--target-sha256",
                "0".repeat(64),
                "checkpoint",
            ),
        ] {
            let mut args = f.request(case, "saved", "32");
            option(&mut args, flag, &value);
            let error = crate::handoff_cli::resume::run(&args, false, true)
                .err()
                .unwrap();
            assert_eq!(error.stage, stage);
            assert!(
                !f.root.join(format!("{case}.wav")).exists()
                    && !f.root.join(format!("{case}-native")).exists()
            );
        }
        let mut overflow = f.request("overflow", "saved", "32");
        overflow.extend(["--device-frame".into(), u64::MAX.to_string()]);
        let error = crate::handoff_cli::resume::run(&overflow, false, true)
            .err()
            .unwrap();
        assert_eq!(error.stage, "restore");
        assert!(error.message.contains("overflow") && !f.root.join("overflow.wav").exists());

        let other_dir = f.root.join("other");
        let source = fs::read_to_string(f.root.join("source.aud"))
            .unwrap()
            .replace("tap(history,3.0)", "tap(history,2.0)");
        LlvmPerFrame
            .build(
                &compile(&source, None).unwrap(),
                &other_dir,
                "target",
                0,
                true,
            )
            .unwrap();
        let mut wrong = f.request("different-image", "saved", "17");
        wrong[0] = other_dir.join("target.dll").to_str().unwrap().to_owned();
        let error = crate::handoff_cli::resume::run(&wrong, false, true)
            .err()
            .unwrap();
        assert_eq!(error.stage, "setup");
        assert!(!f.root.join("different-image.wav").exists());
    }
    println!(
        "HI010_RESUME_HEADLESS runs=8 suffix_words={} evidence={}",
        4 * 726 + 2 * 743,
        root.display()
    );
}

#[test]
#[ignore = "requires a working Windows default stereo endpoint"]
fn saved_checkpoint_resumes_live_on_wasapi_and_reports_confirmed_failure() {
    let root = PathBuf::from(std::env::var_os("MQ_HI010_RESUME_EVIDENCE").unwrap());
    let device = Device::open().unwrap();
    let (rate, capacity) = (device.rate, device.capacity);
    drop(device);
    let cut = 137;
    let total = cut + 3 * capacity + 263;
    for (label, dispatch) in [("native", Dispatch::Native), ("split", Dispatch::Split)] {
        let f = Fixture::build(root.join(label), rate, 2, cut, total, dispatch);
        let args = f.request("actual", "saved", "31");
        fs::write(f.root.join("argv.txt"), args.join("\n")).unwrap();
        let receipt = crate::handoff_cli::resume::run(&args, true, true)
            .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
        f.matches_receipt("actual", &receipt, 0, cut, &f.expected);
        assert!(receipt.contains("\"drained\":true"));
        assert!(receipt.contains(&format!("\"primed_frames\":{capacity}")));
        let refusal = f.request("refusal", "saved", "31");
        let fault = Injection {
            call: Call::Release,
            target: (capacity + 11) as usize,
            code: 0x88890004,
        };
        let (result, observations) = inject(&[fault], || {
            crate::handoff_cli::resume::run(&refusal, true, true)
        });
        let error = result.err().unwrap();
        let [observation] = observations.as_slice() else {
            panic!("expected one release refusal")
        };
        assert_eq!(error.stage, "device");
        assert_eq!(error.device, observation.first as u64);
        assert_eq!(error.transport, u64::from(cut) + error.device);
        assert!(
            error.device >= u64::from(capacity)
                && !error.created
                && !f.root.join("refusal.wav").exists()
        );
        fs::write(
            f.root.join("refusal.txt"),
            format!(
                "device={} transport={} rendered={}\n{}\n",
                error.device, error.transport, observation.end, error.message
            ),
        )
        .unwrap();
        let end = f.request("no-suffix", "last", "31");
        let refused = crate::handoff_cli::resume::run(&end, true, true)
            .err()
            .unwrap();
        assert_eq!(refused.stage, "binding");
        assert!(!f.root.join("no-suffix.wav").exists());
        println!("HI010_RESUME_WASAPI dispatch={label} rate={rate} imported={cut} submitted={} words={} failure_confirmed={}",
                 total - cut, f.expected.len(), error.device);
    }
}

#[test]
#[ignore = "requires a working Windows default stereo endpoint"]
fn live_seek_switches_at_a_confirmed_wasapi_cut() {
    let root = PathBuf::from(std::env::var_os("MQ_HI010_SEEK_EVIDENCE").unwrap());
    let device = Device::open().unwrap();
    let (rate, capacity) = (device.rate, device.capacity);
    drop(device);
    let saved = capacity + 17;
    let total = capacity * 3 + 263;
    for (label, dispatch) in [("native", Dispatch::Native), ("split", Dispatch::Split)] {
        let f = Fixture::build(root.join(label), rate, 2, saved, total, dispatch);
        for (case, from, to) in [
            ("forward", capacity + 7, saved + 113),
            ("backward", capacity * 2 + 11, saved),
        ] {
            let args = seek_request(&f, case, from, to, true);
            fs::write(f.root.join(format!("{case}-argv.txt")), args.join("\n")).unwrap();
            let receipt = crate::handoff_cli::seek::run(&args, true, true)
                .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
            let frames = from + total - to;
            let expected: Vec<_> = f.full[..2 * from as usize]
                .iter()
                .chain(&f.full[2 * to as usize..])
                .copied()
                .collect();
            assert_eq!(expected.len(), 2 * frames as usize);
            assert_eq!(
                fs::read(f.root.join(format!("{case}.wav"))).unwrap(),
                encode_wav_channels(&expected, 2, rate).unwrap()
            );
            assert!(receipt.contains(&format!("\"activation_device_frame\":\"{from}\",\"device_frame\":\"{frames}\",\"transport_frame\":{total},\"generation\":1")));
            assert!(receipt.contains(&format!(
                "\"terminal_checkpoint_sha256\":\"{}\"",
                f.terminal
            )));
            assert!(receipt.contains("\"drained\":true"));
            fs::write(f.root.join(format!("{case}.json")), receipt).unwrap();
            println!("HI010_SEEK_WASAPI dispatch={label} case={case} rate={rate} source={from} destination={to} submitted={frames} words={}", expected.len());
        }
        let from = capacity * 2 + 11;
        let refusal = seek_request(&f, "release-refusal", from, saved, true);
        let fault = Injection {
            call: Call::Release,
            target: from as usize,
            code: 0x88890004,
        };
        let (result, observations) = inject(&[fault], || {
            crate::handoff_cli::seek::run(&refusal, true, true)
        });
        let error = result.err().unwrap();
        let [observed] = observations.as_slice() else {
            panic!("expected one release refusal")
        };
        assert_eq!(error.stage, "device");
        assert_eq!(error.device, u64::from(from));
        assert_eq!(error.transport, u64::from(from));
        assert_eq!(error.activation_frame, Some(from as usize));
        assert_eq!(error.first_replacement_release, None);
        assert_eq!(observed.first, from as usize);
        assert!(!error.created && !f.root.join("release-refusal.wav").exists());
        fs::write(f.root.join("release-refusal.txt"), format!("confirmed_device={} confirmed_transport={} activated={:?} speculative_device_end={}\n{}\n", error.device, error.transport, error.activation_frame, observed.end, error.message)).unwrap();
        let early = seek_request(&f, "before-prime", capacity - 1, saved, true);
        let error = crate::handoff_cli::seek::run(&early, true, true)
            .err()
            .unwrap();
        assert_eq!(error.stage, "binding");
        assert!(!f.root.join("before-prime.wav").exists());
    }
}

#[test]
#[ignore = "requires a working Windows default stereo endpoint"]
fn live_queue_round_trip_plays_dynamic_packets_on_wasapi() {
    let root = PathBuf::from(std::env::var_os("MQ_HI010_QUEUE_EVIDENCE").unwrap());
    let device = Device::open().unwrap();
    let (rate, capacity) = (device.rate, device.capacity);
    drop(device);
    let cut = 137;
    let total = cut + 3 * capacity + 263;
    let hold = 5;
    for (label, dispatch) in [("native", Dispatch::Native), ("split", Dispatch::Split)] {
        let f = Fixture::build(root.join(label), rate, 2, cut, total, dispatch);
        let tape = format!("musicalq-live-packets 1\n0 10 3e000000 00000000\n{} 10 3f000000 -\n{cut} 10 3e800000 -\n{cut} 10 bf000000 00000000\n{} 10 3e000000 -\n{} 10 80000000 -\n", cut-3, cut+113, u64::MAX);
        let tape_path = f.root.join("packets.audpackets");
        fs::write(&tape_path, &tape).unwrap();
        let file = f.root.join("saved.audlive");
        let args = vec![
            f.root.join("dsp/target.dll").to_string_lossy().into_owned(),
            f.root
                .join("recipe.audinterpolation")
                .to_string_lossy()
                .into_owned(),
            tape_path.to_string_lossy().into_owned(),
            file.to_string_lossy().into_owned(),
            "--native-dir".into(),
            f.root
                .join("capture-queue-native")
                .to_string_lossy()
                .into_owned(),
            "--recipe-sha256".into(),
            f.recipe.clone(),
            "--target-sha256".into(),
            f.target.clone(),
            "--bridge-sha256".into(),
            f.capsule.clone(),
            "--bridge-capsule".into(),
            f.root.join("bridge.audramp").to_string_lossy().into_owned(),
            "--frame".into(),
            cut.to_string(),
            "--save-paused".into(),
            "--tape-sha256".into(),
            sha256(tape.as_bytes()),
        ];
        fs::write(f.root.join("capture-queue-argv.txt"), args.join("\n")).unwrap();
        let captured = crate::handoff_cli::queue::run("queue-capture", &args, true)
            .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
        assert!(captured.contains("\"saved_playing\":false,\"queued_packets\":4"));
        fs::write(f.root.join("capture-queue.json"), captured).unwrap();
        let resume_args = |case: &str, block: &str| {
            let mut args = f.request(case, "saved", block);
            args[1] = file.to_string_lossy().into_owned();
            option(
                &mut args,
                "--checkpoint-sha256",
                &sha256(&fs::read(&file).unwrap()),
            );
            let capacity = args
                .iter()
                .position(|arg| arg == "--queue-capacity")
                .unwrap();
            args.drain(capacity..capacity + 2);
            args.extend(["--paused-frames".into(), hold.to_string()]);
            args
        };
        for (operation, case, block) in [
            ("queue-resume", "queue-headless", "37"),
            ("device-queue-resume", "queue-device", "31"),
        ] {
            let args = resume_args(case, block);
            fs::write(f.root.join(format!("{case}-argv.txt")), args.join("\n")).unwrap();
            let receipt = crate::handoff_cli::queue::run(operation, &args, true)
                .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
            assert!(receipt.contains("\"retired_packets\":3,\"pending_packets\":1"));
            if operation == "device-queue-resume" {
                assert!(
                    receipt.contains("\"device_start\":\"0\"")
                        && receipt.contains("\"drained\":true")
                );
            }
            fs::write(f.root.join(format!("{case}.json")), receipt).unwrap();
        }
        let pcm = fs::read(f.root.join("queue-device.wav")).unwrap();
        assert_eq!(fs::read(f.root.join("queue-headless.wav")).unwrap(), pcm);
        let count = (total - cut + hold) as usize;
        let right: Vec<_> = pcm[56..]
            .chunks_exact(8)
            .map(|frame| u32::from_le_bytes(frame[4..8].try_into().unwrap()))
            .collect();
        assert_eq!(right.len(), count);
        assert_eq!(&right[..hold as usize], &[0; 5]);
        assert!(right[hold as usize..hold as usize + 113]
            .iter()
            .all(|&word| word == (-0.125f32).to_bits()));
        assert!(right[hold as usize + 113..]
            .iter()
            .all(|&word| word == 0.03125f32.to_bits()));
        let fault = Injection {
            call: Call::Release,
            target: (capacity + 11) as usize,
            code: 0x88890004,
        };
        let (result, observations) = inject(&[fault], || {
            crate::handoff_cli::queue::run(
                "device-queue-resume",
                &resume_args("queue-refused", "31"),
                true,
            )
        });
        let error = result.err().unwrap();
        let [observed] = observations.as_slice() else {
            panic!("expected a single refused release")
        };
        assert_eq!(error.stage, "device");
        assert_eq!(error.device, observed.first as u64);
        assert_eq!(
            error.transport,
            u64::from(cut) + error.device - u64::from(hold)
        );
        assert!(!f.root.join("queue-refused.wav").exists());
        fs::write(
            f.root.join("queue-refused.txt"),
            format!(
                "confirmed_device={} confirmed_transport={} speculative_device_end={}\n{}\n",
                error.device, error.transport, observed.end, error.message
            ),
        )
        .unwrap();
        println!("HI010_QUEUE_WASAPI dispatch={label} rate={rate} submitted={count} words={} confirmed_after_failure={}", 2*count, error.device);
    }
}
