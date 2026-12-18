//! Replay the exact alternate stereo image through the pinned host.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Instance, Module}, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt, path::PathBuf};

const SOURCE: &str = include_str!("../docs/development/C231/alternate.aud");
const IMAGE: &str = "60738cfbcbfd83656311d75253d75c53e874d5b3f2643ff4d380acb34e5ba0b2";
const METADATA: &str = "25da8c82243c9403c3c6047b1130c35140a36137e36e09979a4901f13ba69c7a";
const QUERY: [u32; 12] = [1, 48, 32, 4, 1, 2, 2, 4096, 0, 0, 8000, 192000];
const FINGERPRINT: u32 = 9027555;
const GUARD: u32 = 0x7fc0_2330;
const LEVELS: [f32; 3] = [-0.75, 0.25, 0.0];
const RATES: [u32; 3] = [8000, 48000, 192000];
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const PARTITIONS: [[&[usize]; 3]; 2] = [[&[31], &[4096], &[5]], [&[0, 1, 30], &[63, 4033], &[2, 3]]];

fn current_mode() -> u32 {
    let mut value = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mode(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, readonly, preserves_flags)); }
}

fn observe<T>(mode: u32, call: impl FnOnce() -> T) -> (T, u32) {
    let original = current_mode();
    set_mode(mode);
    let value = call();
    let after = current_mode();
    set_mode(original);
    (value, after)
}

fn input(frame: usize) -> [f32; 2] {
    [(((7 * frame + 3) % 29) as i32 - 14) as f32 / 16.0, (((11 * frame + 5) % 31) as i32 - 15) as f32 / 16.0]
}

fn write_words(out: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words { out.write_all(&word.to_le_bytes()).unwrap(); }
}

struct Stream { rate: u32, mode: u32, variant: u32 }

impl Stream {
    fn record(&self, out: &mut impl Write, action: [u32; 4], result: (i32, u32), instance: &Instance<'_>) {
        assert_eq!(result.1, self.mode);
        let [kind, phase, start, count] = action;
        write_words(out, [kind, self.rate, self.mode, self.variant, phase, start, count, result.0 as u32, result.1]);
        let state = instance.state_bits();
        assert_eq!(state.len(), 8);
        write_words(out, state.iter().copied());
    }
}

#[test]
fn alternate_host_fixture_matches_the_pinned_planar_layout() {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    assert_eq!(musicalqlang::backend::module_identity(&program).unwrap(), FINGERPRINT);
    assert_eq!(program.state_bytes(), QUERY[2] as usize);
    assert_eq!(program.params.len(), 1);
    assert_eq!(program.states.len(), 3);
    assert_eq!(program.tables.iter().map(|table| table.elements.len()).collect::<Vec<_>>(), [4, 5]);
}

#[test]
#[ignore = "Requires the exact C232 alternate image and a fresh reviewed native plan"]
fn replay_alternate_factory_image() {
    let image_path = PathBuf::from(env::var_os("C233_IMAGE").expect("admitted image"));
    let metadata_path = PathBuf::from(env::var_os("C233_METADATA").expect("admitted factory metadata"));
    let capture = PathBuf::from(env::var_os("C233_CAPTURE").expect("exclusive capture"));
    let expected = env::var("C233_IMAGE_SHA256").expect("reviewed image digest");
    assert!(image_path.is_absolute() && metadata_path.is_absolute() && capture.is_absolute());
    assert_eq!(sha256(&fs::read(metadata_path).unwrap()), METADATA, "factory metadata differs before load");
    let mut held = fs::OpenOptions::new().read(true).share_mode(1).open(&image_path).unwrap();
    let mut image = Vec::new();
    held.read_to_end(&mut image).unwrap();
    assert_eq!((expected.as_str(), sha256(&image).as_str()), (IMAGE, IMAGE), "image digest mismatch before module load");
    let module = unsafe { Module::load(&image_path) }.unwrap();
    let q = module.requirements();
    let query = [q.abi_version, q.struct_size, q.state_bytes, q.state_align, q.parameter_count, q.input_count,
        q.output_count, q.max_frames, q.latency_frames, q.scratch_bytes, q.minimum_sample_rate, q.maximum_sample_rate];
    assert_eq!(query, QUERY);
    let exports = unsafe { module.exports() };
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let mut out = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
    out.write_all(b"MQC233\0\x01").unwrap();
    out.write_all(IMAGE.as_bytes()).unwrap();
    write_words(&mut out, query);
    for rate in RATES {
        for mode in MODES {
            for (variant, partitions) in PARTITIONS.iter().enumerate() {
                let stream = Stream { rate, mode, variant: variant as u32 };
                let (instance, observed) = observe(mode, || module.instance(rate as f32, 4096));
                let mut instance = instance.unwrap();
                instance.check_identity(&program, &image_path).unwrap();
                stream.record(&mut out, [0, 0, 0, 0], (0, observed), &instance);
                let mut start = 0;
                for (phase, partition) in partitions.iter().enumerate() {
                    let result = observe(mode, || instance.set_param(0, LEVELS[phase]));
                    assert_eq!(result, (0, mode));
                    stream.record(&mut out, [1, phase as u32, start as u32, 0], result, &instance);
                    for &count in *partition {
                        let mut inputs = [Vec::with_capacity(count), Vec::with_capacity(count)];
                        for frame in start..start + count {
                            let [first, second] = input(frame);
                            inputs[0].push(first);
                            inputs[1].push(second);
                        }
                        let mut left = vec![f32::from_bits(GUARD); count + 2];
                        let mut right = left.clone();
                        let result = observe(mode, || instance.process_channels(&[&inputs[0], &inputs[1]],
                            &mut [&mut left[1..1 + count], &mut right[1..1 + count]]));
                        assert_eq!(result, (0, mode));
                        for buffer in [&left, &right] { assert_eq!((buffer[0].to_bits(), buffer[count + 1].to_bits()), (GUARD, GUARD)); }
                        stream.record(&mut out, [2, phase as u32, start as u32, count as u32], result, &instance);
                        for buffer in [&left, &right] { write_words(&mut out, buffer[1..1 + count].iter().map(|value| value.to_bits())); }
                        start += count;
                    }
                }
                assert_eq!(start, 4132);
                let before = instance.state_bits().to_vec();
                let result = observe(mode, || unsafe { (exports.set_param)(instance.raw_state(), 1, 2.0) });
                assert_eq!(result, (2, mode));
                assert_eq!(instance.state_bits(), &before);
                stream.record(&mut out, [3, 3, start as u32, 0], result, &instance);
                let result = observe(mode, || instance.reset());
                assert_eq!(result, (0, mode));
                stream.record(&mut out, [4, 3, 0, 0], result, &instance);
                let [first, second] = input(0);
                let inputs = [&first as *const f32, &second as *const f32];
                let (mut left, mut right) = (f32::from_bits(GUARD), f32::from_bits(GUARD));
                let outputs = [&mut left as *mut f32, &mut right as *mut f32];
                let result = observe(mode, || unsafe {
                    (exports.process_channels.unwrap())(instance.raw_state(), inputs.as_ptr(), outputs.as_ptr(), 1)
                });
                assert_eq!(result, (0, mode));
                stream.record(&mut out, [5, 3, 0, 1], result, &instance);
                write_words(&mut out, [left.to_bits(), right.to_bits()]);
            }
        }
    }
    out.flush().unwrap();
}
