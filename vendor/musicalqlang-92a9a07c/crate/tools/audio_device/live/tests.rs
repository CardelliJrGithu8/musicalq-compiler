use super::*;
use crate::audio_device::wasapi::tests::{inject, Call, Injection, Observation};

const DEVICE_INVALIDATED: u32 = 0x88890004;
const RESOURCES_INVALIDATED: u32 = 0x88890026;
const SERVICE_NOT_RUNNING: u32 = 0x88890010;

fn quiet_asset(path: &Path, rate: u32) {
    let frames = rate as usize;
    let mut file = File::create_new(path).unwrap();
    let mut bytes = b"MQAUDIO1".to_vec();
    for word in [1u32, 2, rate, 0] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&(frames as u64).to_le_bytes());
    for frame in 0..frames {
        let envelope = 96.min(frame).min(frames - 1 - frame) as f32 / 128.0;
        let left = ((64i32 - frame as i32 % 128).abs() - 32) as f32 / 4096.0;
        let right = ((48i32 - frame as i32 % 96).abs() - 24) as f32 / 4096.0;
        bytes.extend_from_slice(&(left * envelope).to_le_bytes());
        bytes.extend_from_slice(&(right * envelope).to_le_bytes());
    }
    file.write_all(&bytes).unwrap();
}

fn publish_when_started(exchange: &Path, candidate: &Path, done: &AtomicBool) -> bool {
    let mut record = None;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done.load(Ordering::Acquire) && Instant::now() < deadline {
        if let Ok(text) = fs::read_to_string(exchange.join("started.json")) {
            record = Some(text);
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    let Some(record) = record else {
        return false;
    };
    let token = record
        .split("\"token\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let copied = exchange.join("candidate.dll");
    fs::copy(candidate, &copied).unwrap();
    let ready = exchange.join("candidate.stage");
    fs::write(
        &ready,
        format!("{token}\n{}\n", read_hash(&copied).unwrap()),
    )
    .unwrap();
    fs::rename(ready, exchange.join("candidate.ready")).unwrap();
    true
}

fn write_faults(path: &Path, observations: &[Observation]) {
    let lines = observations
        .iter()
        .map(|row| format!("{:?},{},{}\n", row.call, row.first, row.end))
        .collect::<String>();
    fs::write(path, lines).unwrap();
}

struct Case<'a> {
    name: &'a str,
    inject: &'a [Injection],
    offset: usize,
    recover: bool,
    expected: &'a str,
}

#[test]
#[ignore = "requires the Windows default stereo endpoint and the AD002 retained fixtures"]
fn recover_actual_stream() {
    let fixture = PathBuf::from(std::env::var_os("MQ_RECOVERY_FIXTURES").unwrap());
    let output = PathBuf::from(std::env::var_os("MQ_RECOVERY_EVIDENCE").unwrap());
    let initial = fixture.join("initial.dll");
    let candidate = fixture.join("fresh-build/exchange/candidate.dll");
    let initial_hash = read_hash(&initial).unwrap();
    let device = Device::open().unwrap();
    let rate = device.rate;
    let capacity = device.capacity as usize;
    drop(device);
    let frames = rate as usize;
    let cut = frames / 2 + 17;
    assert!(capacity < frames / 10);
    let asset = output.join("signal.mqaudio");
    quiet_asset(&asset, rate);
    fs::write(
        output.join("device.txt"),
        format!("{rate},{capacity},{frames},{cut}\n"),
    )
    .unwrap();
    let loss = |call, target| Injection {
        call,
        target,
        code: DEVICE_INVALIDATED,
    };
    let cases = [
        Case {
            name: "release-at-cut",
            inject: &[loss(Call::Release, cut)],
            offset: cut,
            recover: true,
            expected: "ok",
        },
        Case {
            name: "wait-then-padding",
            inject: &[
                loss(Call::Wait, frames / 8),
                loss(Call::Padding, frames / 8),
            ],
            offset: cut,
            recover: true,
            expected: "ok",
        },
        Case {
            name: "after-retirement",
            inject: &[Injection {
                call: Call::Padding,
                target: cut + 2 * capacity,
                code: RESOURCES_INVALIDATED,
            }],
            offset: cut,
            recover: true,
            expected: "ok",
        },
        Case {
            name: "repeat-loss",
            inject: &[
                loss(Call::Release, cut),
                loss(Call::Padding, cut + 2 * capacity),
            ],
            offset: cut,
            recover: true,
            expected: "resumed stream failed",
        },
        Case {
            name: "drain-loss",
            inject: &[loss(Call::Padding, frames)],
            offset: cut,
            recover: true,
            expected: "drain is unconfirmed",
        },
        Case {
            name: "stop-loss",
            inject: &[loss(Call::Stop, frames)],
            offset: cut,
            recover: true,
            expected: "stop failed after confirmed drain",
        },
        Case {
            name: "timeout-only",
            inject: &[loss(Call::Wait, frames / 8)],
            offset: cut,
            recover: true,
            expected: "timed out waiting for a render event",
        },
        Case {
            name: "other-failure",
            inject: &[Injection {
                call: Call::Padding,
                target: cut,
                code: SERVICE_NOT_RUNNING,
            }],
            offset: cut,
            recover: true,
            expected: "0x88890010",
        },
        Case {
            name: "opt-out",
            inject: &[loss(Call::Release, cut)],
            offset: cut,
            recover: false,
            expected: "0x88890004",
        },
        Case {
            name: "no-loss",
            inject: &[],
            offset: cut,
            recover: true,
            expected: "ok",
        },
    ];
    for case in cases {
        let area = output.join(case.name);
        fs::create_dir(&area).unwrap();
        let wav = area.join("submitted.wav");
        let exchange = area.join("exchange");
        let mut args = vec![
            "--module".into(),
            initial.as_os_str().to_owned(),
            "--module-sha256".into(),
            initial_hash.clone().into(),
            "--exchange".into(),
            exchange.as_os_str().to_owned(),
            "--out".into(),
            wav.as_os_str().to_owned(),
            "--sample-rate".into(),
            rate.to_string().into(),
            "--frames".into(),
            frames.to_string().into(),
            "--at-frame".into(),
            case.offset.to_string().into(),
            "--block".into(),
            "97".into(),
            "--input".into(),
            asset.as_os_str().to_owned(),
            "--param".into(),
            "0:1065353216".into(),
        ];
        if case.recover {
            args.push("--recover-device".into());
        }
        fs::write(
            area.join("argv.txt"),
            args.iter()
                .map(|arg| arg.to_string_lossy())
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let done = AtomicBool::new(false);
        let (result, seen, published) = thread::scope(|scope| {
            let thread = scope.spawn(|| publish_when_started(&exchange, &candidate, &done));
            let (result, seen) = inject(case.inject, || execute(&args));
            done.store(true, Ordering::Release);
            (result, seen, thread.join().unwrap())
        });
        write_faults(&area.join("faults.csv"), &seen);
        assert!(published, "{} did not publish the candidate", case.name);
        match result {
            Ok(receipt) => {
                fs::write(area.join("result.json"), receipt).unwrap();
                assert_eq!(case.expected, "ok");
                assert!(wav.is_file(), "{} did not publish the WAV", case.name);
            }
            Err(error) => {
                fs::write(area.join("error.txt"), &error).unwrap();
                assert_ne!(case.expected, "ok", "{}: {error}", case.name);
                assert!(error.contains(case.expected), "{}: {error}", case.name);
                assert!(!wav.exists(), "{} published an incomplete WAV", case.name);
            }
        }
        println!("{} passed", case.name);
    }

    let device = Device::open().unwrap();
    let mut samples = vec![0.0; frames * 2];
    let mut recovery = None;
    let (result, _) = inject(&[loss(Call::Padding, frames / 8)], || {
        device.play_recovering(
            &mut samples,
            RecoveryPolicy::Lookahead(0),
            &mut recovery,
            |_, _| Ok(()),
            |_| {},
            |_, _, _| Ok(()),
        )
    });
    let record = recovery.unwrap();
    assert_eq!(record.status, "incompatible-endpoint");
    assert_eq!(record.reopened_capacity, Some(capacity as u32));
    assert!(record.resumed_prime_frames.is_none());
    let Err(error) = result else {
        panic!("incompatible endpoint resumed");
    };
    save_recovery(&output, record, Some(&error)).unwrap();
    println!("incompatible-capacity refusal passed");
}
