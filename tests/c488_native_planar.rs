//! Native replay of the table-free planar images admitted by C488.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::host::{Event, Instance, Module};
use std::{env, fs, path::Path};

const SENTINEL: u32 = 0x7fc0_0488;

fn mxcsr() -> u32 {
    let mut value = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags)); }
}

struct RestoreFp(u32);

impl Drop for RestoreFp {
    fn drop(&mut self) { set_mxcsr(self.0); }
}

fn input_samples(inputs: usize, frames: usize) -> Vec<Vec<f32>> {
    (0..inputs).map(|plane| (0..frames).map(|frame| ((frame + plane * 3) % 31) as f32 - 15.0).collect()).collect()
}

fn events(frames: usize) -> [Event; 4] {
    [Event { offset: 0, index: 0, value: 1.0 }, Event { offset: 7, index: 0, value: -0.5 },
     Event { offset: 7, index: 0, value: 0.25 }, Event { offset: (frames - 1) as u32, index: 0, value: 1.5 }]
}

fn expected(input: &[Vec<f32>], output: usize, frame: usize, frames: usize) -> u32 {
    let gain = if frame == frames - 1 { 1.5 } else if frame >= 7 { 0.25 } else { 1.0 };
    let phase = ((frame & 7) * 2) as f32;
    let sample = if input.is_empty() { 0.0 }
        else if output == 0 { input.iter().skip(1).fold(input[0][frame], |sum, plane| sum + plane[frame]) }
        else { input[output % input.len()][frame] };
    let base = sample * gain + phase;
    (if output == 0 { base } else { base + output as f32 }).to_bits()
}

fn process(instance: &mut Instance<'_>, direct: bool, input: &[&[f32]], output: &mut [&mut [f32]], events: &[Event]) -> i32 {
    if direct { instance.process_channels_events(input, output, events) }
    else { instance.process_channels_events_by_splitting(input, output, events) }
}

fn check_no_effect(module: &Module, input: &[Vec<f32>], outputs: usize, frames: usize, caller_mode: u32) {
    let exports = unsafe { module.exports() };
    let mut state = [0u32; 6];
    assert_eq!(unsafe { (exports.prepare)(state.as_mut_ptr(), 24, 48000.0, frames as u32) }, 0);
    let before = state;
    let samples: Vec<_> = input.iter().map(|values| values.as_ptr()).collect();
    let mut output = vec![vec![f32::from_bits(SENTINEL); frames]; outputs];
    let destinations: Vec<_> = output.iter_mut().map(|values| values.as_mut_ptr()).collect();
    let mut control = events(frames);
    control[3].index = 1;
    let direct = exports.process_channels_events.unwrap();
    let status = unsafe { direct(state.as_mut_ptr(), samples.as_ptr(), destinations.as_ptr(), frames as u32,
                                 control.as_ptr(), control.len() as u32) };
    assert_eq!(status, 4);
    assert_eq!(mxcsr(), caller_mode);
    assert_eq!(state, before);
    assert!(output.iter().flatten().all(|value| value.to_bits() == SENTINEL));
    assert_eq!(unsafe { (exports.release)(state.as_mut_ptr()) }, 0);
}

#[test]
#[ignore = "Requires all exact C488 images admitted and the bounded Native DSP launch"]
fn c488_every_admitted_planar_shape_has_exact_pcm_state_and_events() {
    let root = env::var_os("C488_ADMITTED_ROOT").expect("C488 admitted artifact root");
    let root = Path::new(&root);
    let _restore = RestoreFp(mxcsr());
    let mut images = 0usize;
    let mut words = 0usize;
    let mut refusals = 0usize;
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            let case = root.join(format!("{inputs}-{outputs}"));
            let source = fs::read_to_string(case.join("planar.aud")).unwrap();
            let program = musicalqlang::compile(&source, None).unwrap();
            let frames = if inputs == 8 && outputs == 8 { 4096 } else { 33 };
            let input = input_samples(inputs, frames);
            let controls = events(frames);
            for (mode, direct) in [("ordinary", false), ("events", true)] {
                let dll = case.join(mode).join("public-native.dll");
                let module = unsafe { Module::load(&dll).unwrap() };
                assert_eq!(module.event_requirements().is_some(), direct, "{dll:?}");
                for (caller_mode, partition) in [(0x1f80, [frames, 0, 0]), (0x9fe5, [7, frames - 8, 1])] {
                    let mut instance = module.instance(48000.0, frames as u32).unwrap();
                    assert_eq!(instance.channels(), (inputs, outputs));
                    instance.check_identity(&program, &dll).unwrap();
                    let mut output = vec![vec![f32::from_bits(SENTINEL); frames]; outputs];
                    set_mxcsr(caller_mode);
                    let mut start = 0;
                    for length in partition.into_iter().filter(|&length| length != 0) {
                        let stop = start + length;
                        let source_planes: Vec<_> = input.iter().map(|plane| &plane[start..stop]).collect();
                        let mut destination_planes: Vec<_> = output.iter_mut().map(|plane| &mut plane[start..stop]).collect();
                        let active: Vec<_> = controls.iter().filter(|event| (start..stop).contains(&(event.offset as usize)))
                            .map(|event| Event { offset: event.offset - start as u32, index: event.index, value: event.value }).collect();
                        assert_eq!(process(&mut instance, direct, &source_planes, &mut destination_planes, &active), 0, "{dll:?} frame {start}");
                        assert_eq!(mxcsr(), caller_mode);
                        start = stop;
                    }
                    assert_eq!(start, frames);
                    for (lane, samples) in output.iter().enumerate() {
                        for (frame, sample) in samples.iter().enumerate() {
                            assert_eq!(sample.to_bits(), expected(&input, lane, frame, frames), "{dll:?} lane {lane} frame {frame}");
                            words += 1;
                        }
                    }
                    assert_eq!(&instance.state_bits()[4..], &[frames as u32, 1.5f32.to_bits()], "{dll:?}");
                }
                if direct {
                    check_no_effect(&module, &input, outputs, frames, 0x9fe5);
                    refusals += 1;
                }
                images += 1;
            }
        }
    }
    assert_eq!((images, refusals), (140, 70));
    println!("C488 verified {images} images, {words} PCM words and {refusals} no-effect late event refusals");
}
