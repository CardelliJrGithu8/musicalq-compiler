//! Native execution is selected only by the admitted bounded runner.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::Module, table_resource::sha256};
use std::{
    env, fs,
    io::{BufWriter, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
    ptr,
};

const SOURCE: &str = include_str!("../docs/development/C200/stereo_wrap.aud");
const ADMISSION_SHA: &str = "17dce767e25885ece172ad15856f6e060431047305133a003ee78bb5189f264b";
const WORDS: [u32; 3] = [0x8000_0000, 0x3f00_0000, 0xc000_0000];
const SENTINEL: u32 = 0x7fc0_2030;
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const HEADER: [u32; 4] = [0x4155_4401, 4096, 0x473b_8000, 0x6b60c9];
const SEEDS: [[i32; 2]; 6] = [
    [-1, 1],
    [0, 0],
    [0, 1],
    [0, 2],
    [i32::MAX, i32::MIN],
    [i32::MIN, i32::MAX],
];

fn read_mode() -> u32 {
    let mut value = 0u32;
    unsafe {
        std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags));
    }
    value
}

fn write_mode(value: u32) {
    unsafe {
        std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, readonly, preserves_flags));
    }
}

fn observe(mode: u32, call: impl FnOnce() -> i32) -> (i32, u32) {
    let original = read_mode();
    write_mode(mode);
    let status = call();
    let restored = read_mode();
    write_mode(original);
    (status, restored)
}

fn after(seed: [i32; 2], count: u32) -> [i32; 2] {
    [
        seed[0].wrapping_add(count as i32),
        seed[1].wrapping_sub(count as i32),
    ]
}

fn state(seed: [i32; 2], count: u32) -> [u32; 6] {
    let [left, right] = after(seed, count).map(|i| i as u32);
    [HEADER[0], HEADER[1], HEADER[2], HEADER[3], left, right]
}

fn audio_matches(left: &[f32], right: &[f32], seed: [i32; 2]) -> bool {
    left.iter().zip(right).enumerate().all(|(frame, (l, r))| {
        let [li, ri] = after(seed, frame as u32).map(|i| i.rem_euclid(3) as usize);
        (l.to_bits(), r.to_bits()) == (WORDS[li], WORDS[ri])
    })
}

fn capture_words(trace: &mut impl Write, data: impl IntoIterator<Item = u32>) {
    for word in data {
        trace.write_all(&word.to_le_bytes()).unwrap();
    }
}

fn capture_audio(trace: &mut impl Write, output: &[Vec<f32>; 2]) {
    for channel in output {
        capture_words(trace, channel.iter().map(|sample| sample.to_bits()));
    }
}

fn buffers(count: usize) -> [Vec<f32>; 2] {
    std::array::from_fn(|_| vec![f32::from_bits(SENTINEL); count + 2])
}

fn guard_words(output: &[Vec<f32>; 2]) {
    for channel in output {
        assert_eq!(channel[0].to_bits(), SENTINEL);
        assert_eq!(channel.last().unwrap().to_bits(), SENTINEL);
    }
}

#[test]
fn host_fixture_matches_the_literal_table_and_state_contract() {
    let program = musicalqlang::compile(SOURCE, Some("StereoWrap")).unwrap();
    assert_eq!(program.tables[0].elements, WORDS);
    assert_eq!(
        program
            .outputs
            .iter()
            .map(|output| output.name.as_str())
            .collect::<Vec<_>>(),
        ["left", "right"]
    );
    assert_eq!(after([i32::MAX, i32::MIN], 1), [i32::MIN, i32::MAX]);
    assert_eq!(
        state(SEEDS[0], 0),
        [0x4155_4401, 4096, 0x473b_8000, 0x6b60c9, u32::MAX, 1]
    );
}

#[test]
#[ignore = "Requires the exact C202 admission and a fresh bounded Windows execution plan"]
fn replay_admitted_stereo_table() {
    let image_path =
        PathBuf::from(env::var_os("C203_IMAGE").expect("admitted image path required"));
    let admission = PathBuf::from(env::var_os("C203_ADMISSION").expect("admission path required"));
    let target =
        PathBuf::from(env::var_os("C203_CAPTURE").expect("exclusive capture path required"));
    let expected = env::var("C203_IMAGE_SHA256").expect("admitted image digest required");
    assert!(image_path.is_absolute() && admission.is_absolute() && target.is_absolute());
    let admitted = fs::read(admission).unwrap();
    assert_eq!(
        sha256(&admitted),
        ADMISSION_SHA,
        "wrong C202 receipt before load"
    );
    assert_eq!(expected.len(), 64);
    let text = std::str::from_utf8(&admitted).unwrap();
    let image_record = text
        .split_once("  \"image\": {")
        .unwrap()
        .1
        .split_once("\n  },")
        .unwrap()
        .0;
    assert!(image_record.contains(&format!("\"sha256\": \"{expected}\"")));
    let mut held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&image_path)
        .unwrap();
    let mut image = Vec::new();
    held.read_to_end(&mut image).unwrap();
    assert_eq!(
        sha256(&image),
        expected,
        "image digest mismatch before load"
    );

    let path = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(target)
        .unwrap();
    let mut trace = BufWriter::new(path);
    trace.write_all(b"MQC203\0\x01").unwrap();
    capture_words(&mut trace, [std::process::id()]);
    trace.write_all(expected.as_bytes()).unwrap();
    let module = unsafe { Module::load(&image_path) }.unwrap();
    let requirements = module.requirements();
    let query = [
        requirements.abi_version,
        requirements.struct_size,
        requirements.state_bytes,
        requirements.state_align,
        requirements.parameter_count,
        requirements.input_count,
        requirements.output_count,
        requirements.max_frames,
        requirements.latency_frames,
        requirements.scratch_bytes,
        requirements.minimum_sample_rate,
        requirements.maximum_sample_rate,
    ];
    assert_eq!(query, [1, 48, 24, 4, 0, 0, 2, 4096, 0, 0, 8000, 192000]);
    assert!(module.event_requirements().is_none());
    capture_words(&mut trace, query);
    let program = musicalqlang::compile(SOURCE, Some("StereoWrap")).unwrap();
    for mode in MODES {
        for (variant, partitions) in [&[4096][..], &[0, 1, 2, 63, 64, 3966][..]]
            .into_iter()
            .enumerate()
        {
            let mut instance = module.instance(48000.0, 4096).unwrap();
            instance.check_identity(&program, &image_path).unwrap();
            let mut start = 0;
            for &count in partitions {
                let mut output = buffers(count as usize);
                let [left, right] = &mut output;
                let (status, restored) = observe(mode, || {
                    instance.process_channels(
                        &[],
                        &mut [
                            &mut left[1..1 + count as usize],
                            &mut right[1..1 + count as usize],
                        ],
                    )
                });
                assert_eq!((status, restored), (0, mode));
                assert_eq!(instance.state_bits(), state(SEEDS[0], start + count));
                guard_words(&output);
                assert!(audio_matches(
                    &output[0][1..1 + count as usize],
                    &output[1][1..1 + count as usize],
                    after(SEEDS[0], start)
                ));
                capture_words(
                    &mut trace,
                    [
                        1,
                        mode,
                        variant as u32,
                        start,
                        count,
                        status as u32,
                        restored,
                    ],
                );
                capture_words(&mut trace, instance.state_bits().iter().copied());
                capture_audio(&mut trace, &output);
                start += count;
            }
            assert_eq!(start, 4096);
        }
    }

    let export = unsafe { module.exports() };
    let process = export.process_channels.unwrap();
    for mode in MODES {
        for seed in SEEDS {
            for count in [0, 1, 7, 4095, 4096] {
                let mut bank = [SENTINEL; 8];
                let state_ptr = ptr::addr_of_mut!(bank).cast::<u32>().wrapping_add(1);
                let prep = unsafe { (export.prepare)(state_ptr, 24, 48000.0, 4096) };
                assert_eq!((prep, &bank[1..7]), (0, state(SEEDS[0], 0).as_slice()));
                bank[5..7].copy_from_slice(&seed.map(|i| i as u32));
                let mut output = buffers(count as usize);
                let [left, right] = &mut output;
                let outputs = [left[1..].as_mut_ptr(), right[1..].as_mut_ptr()];
                let array = if count == 0 {
                    ptr::null()
                } else {
                    outputs.as_ptr()
                };
                let (status, restored) = observe(mode, || unsafe {
                    process(state_ptr, ptr::null(), array, count)
                });
                assert_eq!((status, restored), (0, mode));
                assert_eq!(&bank[1..7], &state(seed, count));
                guard_words(&output);
                assert!(audio_matches(
                    &output[0][1..1 + count as usize],
                    &output[1][1..1 + count as usize],
                    seed
                ));
                let finished = bank;
                let release = unsafe { (export.release)(state_ptr) };
                assert_eq!((release, bank[0], bank[7]), (0, SENTINEL, SENTINEL));
                capture_words(
                    &mut trace,
                    [
                        2,
                        mode,
                        seed[0] as u32,
                        seed[1] as u32,
                        count,
                        prep as u32,
                        status as u32,
                        restored,
                        release as u32,
                    ],
                );
                capture_words(&mut trace, finished);
                capture_audio(&mut trace, &output);
            }
        }
        for variant in 0..7 {
            let mut bank = [SENTINEL; 8];
            let state_ptr = ptr::addr_of_mut!(bank).cast::<u32>().wrapping_add(1);
            assert_eq!(unsafe { (export.prepare)(state_ptr, 24, 48000.0, 4096) }, 0);
            let mut output = buffers(4);
            let [left, right] = &mut output;
            let mut outputs = [left[1..].as_mut_ptr(), right[1..].as_mut_ptr()];
            let mut count = 4;
            let expected_status = match variant {
                0 => 3,
                1 => {
                    outputs[1] = ptr::null_mut();
                    3
                }
                2 => {
                    outputs[1] = outputs[0];
                    3
                }
                3 => {
                    outputs[1] = unsafe { outputs[0].add(1) };
                    3
                }
                4 => {
                    outputs[1] = state_ptr.cast();
                    3
                }
                5 => {
                    count = 4097;
                    2
                }
                6 => {
                    bank[1] ^= 1;
                    1
                }
                _ => unreachable!(),
            };
            let array = if variant == 0 {
                ptr::null()
            } else {
                outputs.as_ptr()
            };
            let before = bank;
            let (status, restored) = observe(mode, || unsafe {
                process(state_ptr, ptr::null(), array, count)
            });
            assert_eq!((status, restored, bank), (expected_status, mode, before));
            assert!(output
                .iter()
                .flatten()
                .all(|sample| sample.to_bits() == SENTINEL));
            capture_words(
                &mut trace,
                [3, mode, variant, count, status as u32, restored],
            );
            capture_words(&mut trace, bank);
            capture_audio(&mut trace, &output);
        }
    }
    drop(module);
    drop(held);
    capture_words(&mut trace, [0]);
    trace.flush().unwrap();
    trace.get_ref().sync_all().unwrap();
}
