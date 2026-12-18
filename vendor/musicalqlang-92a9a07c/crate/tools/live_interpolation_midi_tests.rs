use super::*;
use crate::automation_store::Timeline;
use musicalqlang::{
    backend::{Backend, Llvm},
    compile,
};

const MAP: &str = "musicalq-midi-map 1\ncc 1 7 10\nnote 1 60 11\nnote 1 61 12\n";
const REPLAY: &str = concat!(
    "musicalq-midi-packets 1\n",
    "0 007f07b0\n0 00403c90\n0 00203d90\n",
    "1 00003c90\n2 007f07b1\n2 000009c0\n3 00073d80\n",
    "4 007f3c90\n4 00603d90\n5 00007bb0\n",
    "6 000007b0\n6 004007b0\n7 000000f8\n8 003708b0\n",
    "9 00643d90\n10 000078b0\n"
);

#[test]
fn midi_map_and_millisecond_routing_refuse_invalid_roles_and_preserve_ties() {
    let ids = BTreeMap::from([(10, 3), (11, 2), (12, 0)]);
    let routes = Routes::parse(MAP, &ids).unwrap();
    for fault in [
        MAP.replace("cc 1", "cc 0"),
        MAP.replace("7 10", "120 10"),
        MAP.replace("60 11", "60 99"),
        MAP.replace("61 12", "61 10"),
        MAP.replace("61 12", "60 12"),
        MAP.replace("note 1", "note 17"),
    ] {
        assert!(Routes::parse(&fault, &ids).is_err());
    }
    assert!(packets(&REPLAY.replace("10 000078b0", "1 000078b0")).is_err());
    assert!(packets(&REPLAY.replace("007f07b0", "FF7f07b0")).is_err());
    assert_eq!(due_frame(100, 44100, 1), 145);
    assert_eq!(due_frame(100, 44100, 10), 541);
    let mut updates = Vec::with_capacity(16);
    routes.route(0x003f3d90, 250, &mut updates).unwrap();
    routes.route(0x00023c80, 250, &mut updates).unwrap();
    routes.route(0x00007bb0, 250, &mut updates).unwrap();
    let observed: Vec<_> = updates
        .iter()
        .map(|update| (update.id, update.frame, update.target.unwrap()))
        .collect();
    assert_eq!(
        observed,
        [
            (12, 250, (63.0f32 / 127.0).to_bits()),
            (11, 250, 0),
            (11, 250, 0),
            (12, 250, 0)
        ]
    );
    assert!(routes.route(0x008007b0, 260, &mut updates).is_err());
    assert!(routes.route(0x007f0770, 260, &mut updates).is_err());
    assert_eq!(updates.len(), 4);

    let mut mock = Source {
        port: None,
        replay: vec![
            Packet {
                milliseconds: 2,
                word: 0x007f07b0,
            },
            Packet {
                milliseconds: 1,
                word: 0x000007b0,
            },
        ]
        .into_iter(),
        pending: None,
        startup: None,
        last: 0,
        seen: 0,
        ignored: 0,
    };
    mock.next(100, 48000, 196, &routes, &mut updates).unwrap();
    assert!(updates.is_empty());
    assert!(mock
        .next(100, 48000, 197, &routes, &mut updates)
        .unwrap_err()
        .contains("backward"));
}

#[test]
#[ignore = "requires a working Windows default stereo endpoint"]
fn midi_replay_submits_exact_native_stereo_and_refuses_uncommitted_failures() {
    let root = std::path::PathBuf::from(std::env::var_os("MQ_HI010_MIDI_EVIDENCE").unwrap());
    let device = Device::open().unwrap();
    let (rate, origin) = (device.rate, device.capacity);
    drop(device);
    let frames = origin + rate / 25;
    let source = "processor MIDI { param control:f32=0.0 id 10; param first:f32=0.0 id 11; param second:f32=0.0 id 12; output left:sample; output right:sample; process { left=control*(1.0/128.0); right=first*(1.0/128.0)+second*(1.0/64.0); } }";
    let program = compile(source, None).unwrap();
    let native = root.join("image");
    Llvm.build(&program, &native, "target", 3, true).unwrap();
    let image = native.join("target.dll");
    let recipe_file = root.join("startup.audinterpolation");
    let map_file = root.join("routes.txt");
    let replay_file = root.join("packets.txt");
    let malformed_file = root.join("malformed.txt");
    let outside_file = root.join("past-end.txt");
    fs::write(&map_file, MAP).unwrap();
    fs::write(&replay_file, REPLAY).unwrap();
    fs::write(&malformed_file, REPLAY.replace("007f07b0", "008007b0")).unwrap();
    fs::write(&outside_file, format!("{REPLAY}9999 007f07b0\n")).unwrap();
    let recipe = Recipe::capture(
        source.into(),
        Timeline::capture(&program, &[]).unwrap().encode(),
        None,
        None,
        None,
        interpolation_session_store::Config {
            rate,
            block: 127,
            total: frames,
            dispatch: crate::streamed_interpolation::Dispatch::Native,
        },
        vec![],
    )
    .unwrap()
    .encode();
    fs::write(&recipe_file, &recipe).unwrap();
    let recipe_pin = sha256(&recipe);
    let image_pin = sha256(&fs::read(&image).unwrap());
    let args = |label: &str, source: &str, value: &Path, capacity: &str, block: &str| {
        [
            image.to_str().unwrap(),
            recipe_file.to_str().unwrap(),
            map_file.to_str().unwrap(),
            root.join(format!("{label}.wav")).to_str().unwrap(),
            "--native-dir",
            root.join(format!("{label}-native")).to_str().unwrap(),
            "--recipe-sha256",
            &recipe_pin,
            "--target-sha256",
            &image_pin,
            source,
            value.to_str().unwrap(),
            "--callback-block",
            block,
            "--queue-capacity",
            capacity,
            "--json",
        ]
        .map(str::to_string)
    };
    let transitions = [
        (0, [127, 64, 32]),
        (1, [127, 0, 32]),
        (3, [127, 0, 0]),
        (4, [127, 127, 96]),
        (5, [127, 0, 0]),
        (6, [64, 0, 0]),
        (9, [64, 0, 100]),
        (10, [64, 0, 0]),
    ];
    let mut expected = Vec::new();
    for frame in 0..frames {
        let values = transitions
            .iter()
            .rev()
            .find(|&&(ms, _)| origin + ((rate * ms + 999) / 1000) <= frame)
            .map_or([0; 3], |&(_, values)| values);
        let gain = values.map(|word| word as f32 / 127.0);
        expected.extend([gain[0] / 128.0, gain[1] / 128.0 + gain[2] / 64.0]);
    }
    let wav = encode_wav_channels(&expected, 2, rate).unwrap();
    fs::write(root.join("expected.wav"), &wav).unwrap();
    fs::write(
        root.join("device.txt"),
        format!("{rate},{origin},{frames}\n"),
    )
    .unwrap();
    for (label, block) in [("narrow", "17"), ("wide", "127")] {
        let receipt = run(&args(label, "--replay", &replay_file, "32", block), true)
            .unwrap_or_else(|error| panic!("{}: {}", error.stage, error.message));
        fs::write(root.join(format!("{label}.json")), &receipt).unwrap();
        assert_eq!(fs::read(root.join(format!("{label}.wav"))).unwrap(), wav);
        for key_value in [
            "\"messages_seen\":16",
            "\"messages_ignored\":4",
            "\"updates_applied\":14",
            "\"late_updates\":0",
            "\"pending_messages\":0",
            "\"callback_allocations\":0",
        ] {
            assert!(
                receipt.contains(key_value),
                "{key_value} is missing from {receipt}"
            );
        }
    }
    for (label, replay, capacity, expected_frame, needle) in [
        (
            "malformed",
            &malformed_file,
            "32",
            origin,
            "malformed complete",
        ),
        (
            "window-full",
            &replay_file,
            "1",
            origin,
            "prepared target capacity",
        ),
        ("past-end", &outside_file, "32", 0, "past the end"),
    ] {
        let error = run(&args(label, "--replay", replay, capacity, "17"), true)
            .err()
            .unwrap();
        assert_eq!(error.stage, "midi");
        assert_eq!(error.device, u64::from(expected_frame));
        assert!(error.message.contains(needle));
        assert!(!root.join(format!("{label}.wav")).exists());
        fs::write(
            root.join(format!("{label}.error.txt")),
            format!("{}\n{}", error.device, error.message),
        )
        .unwrap();
    }
    println!(
        "HI010_MIDI rate={rate} origin={origin} frames={frames} exact_words={} windows=2",
        expected.len()
    );
}
