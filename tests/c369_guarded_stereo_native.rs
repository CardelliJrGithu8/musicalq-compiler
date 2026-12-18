#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{
    host::{Instance, ParameterEvent, ProcessError},
    plan::{DelayPolicy, Plan},
    reference::Evaluator,
};
use musicalqlang::table_resource::sha256;
use std::{fs, io::Write, path::{Path, PathBuf}};

const SOURCE: &str = include_str!("../docs/development/C368/stereo_02.aud");
const FRAMES: usize = 4482;
const PARTITIONS: &[(&str, &[usize])] = &[
    ("wide", &[0, 1, 64, 4096, 257, 64]),
    ("split", &[0, 1, 31, 33, 1024, 1024, 1024, 1024, 128, 129, 1, 63]),
];
const IMAGES: &[(&str, &str)] = &[
    ("baseline-0", "78c30d1881277bbeffd3b146c583cde6c59b2db59d7a7e4b0576fbad26a26eda"),
    ("baseline-3", "30bf21869ccb11012b44648fd8306b2d9db603cf162de9d7f6769a30e5c543e1"),
    ("guarded-0", "e4843a04bf713ca253375ae346def3abe0c80e3d22cada6402ec2a65c2430c98"),
    ("guarded-3", "f3b2af6422ad239ede4b378e3dffc73289aedf849b46e57f963b03a90449340c"),
];

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe {
        std::arch::asm!("stmxcsr [{address}]", address = in(reg) &mut value, options(nostack, preserves_flags));
    }
    value
}

fn with_mode<T>(mode: u32, call: impl FnOnce() -> T) -> T {
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            unsafe {
                std::arch::asm!("ldmxcsr [{address}]", address = in(reg) &self.0, options(nostack, preserves_flags));
            }
        }
    }
    let _restore = Restore(mxcsr());
    unsafe {
        std::arch::asm!("ldmxcsr [{address}]", address = in(reg) &mode, options(nostack, preserves_flags));
    }
    let value = call();
    assert_eq!(mxcsr(), mode);
    value
}

fn events(plan: &Plan) -> Vec<ParameterEvent> {
    assert_eq!(plan.parameter_initial[0], 0.25f32.to_bits());
    let mut events = Vec::new();
    let mut write = |offset, parameter, value| events.push(ParameterEvent { offset, parameter, value });
    for voice in 0..8u32 {
        let first = 1 + 4 * voice;
        assert_eq!(plan.parameter_initial[first as usize..first as usize + 4], [0, 0, 220.0f32.to_bits(), 0]);
        write(0, first + 2, 220.0 + 11.0 * voice as f32);
        write(0, first + 3, 0.625);
        write(0, first, 1.0);
        write(1023, first + 1, 1.0);
        write(2048, first, 2.0);
    }
    for (frame, value) in [(1, 0.625), (32, 0.125), (65, 0.75), (1089, 0.375),
                           (4096, 0.6875), (4481, 0.25), (4481, 0.5625)] {
        write(frame, 0, value);
    }
    events.sort_by_key(|event| event.offset);
    events
}

#[derive(Default, PartialEq, Eq, Debug)]
struct Capture {
    pcm: Vec<u32>,
    state: Vec<Vec<u32>>,
}

fn words(floats: &[f32]) -> impl Iterator<Item = u32> + '_ {
    floats.iter().map(|word| word.to_bits())
}

fn snapshot(instance: &Instance) -> Vec<u32> {
    instance.state().iter().copied().chain(instance.rings().iter().copied())
        .chain(words(instance.parameters())).collect()
}

fn write_capture(capture: &Capture, path: &Path) {
    let mut file = std::io::BufWriter::new(fs::File::create_new(path).unwrap());
    for word in capture.pcm.iter().chain(capture.state.iter().flatten()) {
        file.write_all(&word.to_le_bytes()).unwrap();
    }
    file.flush().unwrap();
}

fn reference(plan: &Plan, rate: f32, input: &[Vec<f32>; 2], events: &[ParameterEvent], chunks: &[usize]) -> Capture {
    let mut evaluator = Evaluator::new(plan);
    let mut result = Capture::default();
    let mut events = events.iter().peekable();
    for &frames in chunks {
        let start = result.pcm.len() / 2;
        for frame in start..start + frames {
            while events.peek().is_some_and(|event| event.offset as usize == frame) {
                let event = events.next().unwrap();
                evaluator.parameters_mut()[event.parameter as usize] = event.value;
            }
            let mut outputs = [0.0; 2];
            evaluator.tick_channels(plan, &[input[0][frame], input[1][frame]], rate, &mut outputs);
            result.pcm.extend(words(&outputs));
        }
        let mut state: Vec<_> = words(evaluator.state()).chain(evaluator.rings()).collect();
        state.extend(words(evaluator.parameters_mut()));
        result.state.push(state);
    }
    assert!(events.next().is_none());
    result
}

fn process(instance: &mut Instance, input: [&[f32]; 2], events: &[ParameterEvent], in_place: bool, mode: u32) -> CaptureResult {
    let [left, right] = input;
    let (mut a, mut b);
    let status;
    if in_place {
        (a, b) = (left.to_vec(), right.to_vec());
        status = with_mode(mode, || instance.process_channels_in_place(&mut [&mut a, &mut b], events));
    } else {
        let sentinel = f32::from_bits(0x7fc0_dead);
        (a, b) = (vec![sentinel; left.len()], vec![sentinel; right.len()]);
        status = with_mode(mode, || instance.process_channels_events(&[left, right], &mut [&mut a, &mut b], events));
    }
    (status, words(&a).zip(words(&b)).flat_map(|(a, b)| [a, b]).collect())
}
type CaptureResult = (Result<(), ProcessError>, Vec<u32>);

fn native(path: &Path, plan: &Plan, rate: f32, input: &[Vec<f32>; 2], events: &[ParameterEvent],
          chunks: &[usize], in_place: bool, mode: u32) -> Capture {
    // SAFETY: The bounded launcher holds the exact independently admitted PE image.
    let mut instance = unsafe { Instance::load(path, plan, rate) }.unwrap();
    let mut result = Capture::default();
    for &frames in chunks {
        let start = result.pcm.len() / 2;
        let selected: Vec<_> = events.iter().filter(|event| (start..start + frames).contains(&(event.offset as usize)))
            .map(|event| ParameterEvent { offset: event.offset - start as u32, ..*event }).collect();
        let (status, output) = process(&mut instance, [&input[0][start..start + frames], &input[1][start..start + frames]],
            &selected, in_place, mode);
        status.unwrap();
        result.pcm.extend(output);
        result.state.push(snapshot(&instance));
    }
    let inputs = [&input[0][0..17], &input[1][0..17]];
    let invalid = [
        ParameterEvent { offset: 0, parameter: 0, value: 0.9375 },
        ParameterEvent { offset: 16, parameter: 38, value: 0.0 },
    ];
    let (status, output) = process(&mut instance, inputs, &invalid, in_place, mode);
    assert!(matches!(status, Err(ProcessError::InvalidEvents)));
    let expected: Vec<_> = if in_place {
        words(inputs[0]).zip(words(inputs[1])).flat_map(|(a, b)| [a, b]).collect()
    } else {
        vec![0x7fc0_dead; 34]
    };
    assert_eq!(output, expected);
    assert_eq!(&snapshot(&instance), result.state.last().unwrap());
    result
}

#[test]
#[ignore = "requires exact admitted C369 artifacts and a bounded native launch"]
fn c369_guarded_stereo_rings_match_reference() {
    let images = PathBuf::from(std::env::var_os("MUSICALQ_C369_IMAGES").unwrap());
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let plan = Plan::lower_with_delays(&musicalqlang::compile(SOURCE, None).unwrap(), DelayPolicy::Ring).unwrap();
    assert_eq!((plan.state_initial.len(), plan.ring_words(), plan.parameter_initial.len()), (64, 22, 38));
    let events = events(&plan);
    let paths: Vec<_> = IMAGES.iter().map(|&(label, digest)| {
        let directory = images.join(label);
        let path = directory.join("llvm-lanes.dll");
        assert_eq!(sha256(&fs::read(&path).unwrap()), digest);
        assert_eq!(fs::read(directory.join("llvm-lanes.plan")).unwrap(), plan.dump().as_bytes());
        (label, path)
    }).collect();
    let input = [
        (0..FRAMES as i32).map(|i| ((i * 19 % 257) - 128) as f32 / 512.0).collect(),
        (0..FRAMES as i32).map(|i| ((i * 23 % 509) - 254) as f32 / 1024.0).collect(),
    ];
    for (rate, mode) in [(44100, 0x3fa1), (96000, 0xdfc0)] {
        let mut frontier: Option<Capture> = None;
        for &(partition, chunks) in PARTITIONS {
            let expected = reference(&plan, rate as f32, &input, &events, chunks);
            assert_eq!(expected.pcm.len(), 2 * FRAMES);
            assert!(expected.pcm.iter().all(|&word| f32::from_bits(word).is_finite()));
            assert!(expected.pcm.chunks_exact(2).any(|frame| frame[0] != frame[1]));
            let name = format!("{rate}-{partition}");
            write_capture(&expected, &output.join(format!("{name}-reference.bin")));
            for (image, path) in &paths {
                for (geometry, in_place) in [("disjoint", false), ("in-place", true)] {
                    let actual = native(path, &plan, rate as f32, &input, &events, chunks, in_place, mode);
                    write_capture(&actual, &output.join(format!("{name}-{image}-{geometry}.bin")));
                    assert!(actual.pcm == expected.pcm, "{name} {image} {geometry} PCM mismatch");
                    assert!(actual.state == expected.state, "{name} {image} {geometry} state mismatch");
                }
            }
            if let Some(wide) = &frontier {
                assert_eq!(wide.pcm, expected.pcm);
                assert_eq!(wide.state.last(), expected.state.last());
            } else {
                frontier = Some(expected);
            }
        }
    }
    let summary = format!("host_avx2={}\nframes={FRAMES}\nparameter_events={}\nlate_event_refusals=32\n",
        std::is_x86_feature_detected!("avx2"), events.len());
    fs::write(output.join("FEATURES.txt"), &summary).unwrap();
    print!("{summary}");
}
