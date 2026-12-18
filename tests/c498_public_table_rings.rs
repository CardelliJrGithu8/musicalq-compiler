//! Compare the admitted mixed public Native kernels with the scalar Plan evaluator.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{plan::Plan, public, reference::Evaluator};
use musicalqlang::host::{Event, Module};
use std::{env, fs, path::Path, ptr};

const FRAMES: usize = 4096;
const SENTINEL: u32 = 0x7fc0_0498;

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags)); }
}

struct RestoreFp(u32);
impl Drop for RestoreFp { fn drop(&mut self) { set_mxcsr(self.0); } }

fn reference(plan: &Plan, input: &[Vec<f32>], outputs: usize, controls: &[Event]) -> (Vec<Vec<u32>>, Vec<u32>) {
    let mut model = Evaluator::new(plan);
    let mut events = controls.iter().peekable();
    let mut pcm = vec![Vec::with_capacity(FRAMES); outputs];
    let mut from = vec![0.0; input.len()];
    let mut to = vec![0.0; outputs];
    for frame in 0..FRAMES {
        while events.peek().is_some_and(|event| event.offset as usize == frame) {
            let event = events.next().unwrap();
            model.parameters_mut()[event.index as usize] = event.value;
        }
        for (sample, lane) in from.iter_mut().zip(input) { *sample = lane[frame]; }
        model.tick_channels(plan, &from, 48000.0, &mut to);
        for (&word, lane) in to.iter().zip(&mut pcm) { lane.push(word.to_bits()); }
    }
    assert_eq!(model.state()[0].to_bits(), FRAMES as u32);
    let interleaved = model.rings();
    let mut at = 0;
    let mut state = Vec::with_capacity(interleaved.len());
    let mut histories = Vec::with_capacity(interleaved.len());
    for delay in &plan.delays {
        let end = at + delay.capacity as usize + 1;
        state.push(interleaved[at]);
        histories.extend_from_slice(&interleaved[at + 1..end]);
        at = end;
    }
    assert_eq!(at, interleaved.len());
    state.extend(histories);
    (pcm, state)
}

fn bad_event(module: &Module, state_bytes: usize, input: &[Vec<f32>], outputs: usize) {
    let exports = unsafe { module.exports() };
    let mut state = vec![0u32; state_bytes / 4];
    let state_ptr = state.as_mut_ptr();
    assert_eq!(unsafe { (exports.prepare)(state_ptr, state_bytes as u32, 48000.0, FRAMES as u32) }, 0);
    let before = state.clone();
    let from: Vec<_> = input.iter().map(|lane| lane.as_ptr()).collect();
    let from = if from.is_empty() { ptr::null() } else { from.as_ptr() };
    let mut output = vec![vec![f32::from_bits(SENTINEL); FRAMES]; outputs];
    let to: Vec<_> = output.iter_mut().map(|lane| lane.as_mut_ptr()).collect();
    let mut events: Vec<_> = (0..FRAMES as u32).map(|offset| Event { offset, index: 0, value: 3.5 }).collect();
    events.last_mut().unwrap().index = 1;
    let process = exports.process_channels_events.unwrap();
    assert_eq!(unsafe { process(state_ptr, from, to.as_ptr(), FRAMES as u32, events.as_ptr(), FRAMES as u32) }, 4);
    assert_eq!(state, before);
    assert!(output.iter().flatten().all(|sample| sample.to_bits() == SENTINEL));
    assert_eq!(unsafe { (exports.release)(state_ptr) }, 0);
}

#[test]
#[ignore = "Requires exact C498 admitted images and the bounded Native launch"]
fn c498_public_native_table_rings() {
    let root = env::var_os("C498_ADMITTED_ROOT").unwrap();
    let root = Path::new(&root);
    let _restore = RestoreFp(mxcsr());
    let controls = [(0, -3.0), (7, 3.5), (7, 2.5), (9, 3.5), (63, 99.0), (4095, f32::from_bits(SENTINEL))]
        .map(|(offset, value)| Event { offset, index: 0, value });
    let mut counts = (0, 0, 0, 0);
    for (name, inputs, outputs, capacity) in [("0-2", 0, 2, 9), ("3-2", 3, 2, 9), ("8-8", 8, 8, 9), ("3-2-large", 3, 2, 96000)] {
        let case = root.join(name);
        let program = musicalqlang::compile(&fs::read_to_string(case.join("table-ring.aud")).unwrap(), None).unwrap();
        let plan = public::lower(&program).unwrap();
        assert_eq!(plan.tables.iter().map(Vec::len).collect::<Vec<_>>(), [5, 4]);
        assert_eq!(plan.delays.iter().map(|d| d.capacity).collect::<Vec<_>>(), [5, capacity]);
        let input: Vec<Vec<_>> = (0..inputs).map(|ch| (0..FRAMES).map(|i| ((i + ch * 3) % 11) as f32 - 5.0).collect()).collect();
        let (pcm, rings) = reference(&plan, &input, outputs, &controls);
        if inputs == 0 {
            assert_eq!(&pcm[0][..2], &[0f32.to_bits(), 10f32.to_bits()]);
            assert_eq!(&pcm[1][..2], &[(-2f32).to_bits(), (-1f32).to_bits()]);
        }
        for (variant, direct) in [("ordinary", false), ("events", true)] {
            let image = case.join(variant).join("stereo-public.dll");
            let module = unsafe { Module::load(&image).unwrap() };
            assert_eq!(module.event_requirements().is_some(), direct);
            for (mode, chunks) in [(0x1f80, &[FRAMES][..]), (0xffe5, &[7, 56, 1, FRAMES - 65, 1][..])] {
                let mut instance = module.instance(48000.0, FRAMES as u32).unwrap();
                instance.check_identity(&program, &image).unwrap();
                assert_eq!(instance.channels(), (inputs, outputs));
                let mut output = vec![vec![f32::from_bits(SENTINEL); FRAMES]; outputs];
                set_mxcsr(mode);
                let mut start = 0;
                for &length in chunks {
                    let stop = start + length;
                    let from: Vec<_> = input.iter().map(|lane| &lane[start..stop]).collect();
                    let mut to: Vec<_> = output.iter_mut().map(|lane| &mut lane[start..stop]).collect();
                    let local: Vec<_> = controls.iter().filter(|e| (start..stop).contains(&(e.offset as usize)))
                        .map(|e| Event { offset: e.offset - start as u32, index: e.index, value: e.value }).collect();
                    let status = if direct { instance.process_channels_events(&from, &mut to, &local) }
                                 else { instance.process_channels_events_by_splitting(&from, &mut to, &local) };
                    assert_eq!(status, 0, "{name}/{variant} at {start}");
                    assert_eq!(mxcsr(), mode);
                    start = stop;
                }
                assert_eq!(start, FRAMES);
                for (channel, (actual, want)) in output.iter().zip(&pcm).enumerate() {
                    for (frame, (&sample, &word)) in actual.iter().zip(want).enumerate() {
                        assert_eq!(sample.to_bits(), word, "{name}/{variant} channel {channel} frame {frame}");
                    }
                    counts.1 += actual.len();
                }
                let state = instance.state_bits();
                assert_eq!(state[3] >> 20, 1);
                assert_eq!(&state[4..7], &[program.state_bytes() as u32, FRAMES as u32, SENTINEL]);
                assert_eq!(&state[7..], rings);
                counts.2 += rings.len();
                assert_eq!(instance.reset(), 0);
                assert_eq!(&instance.state_bits()[5..7], &[0, SENTINEL]);
                assert!(instance.state_bits()[7..].iter().all(|&word| word == 0));
                assert_eq!(mxcsr(), mode);
            }
            if direct {
                bad_event(&module, program.state_bytes(), &input, outputs);
                assert_eq!(mxcsr(), 0xffe5);
                counts.3 += 1;
            }
            counts.0 += 1;
        }
    }
    assert_eq!(counts, (8, 229376, 384220, 4));
    println!("C498 verified {} images, {} PCM words, {} ring-state words and {} no-effect event refusals", counts.0, counts.1, counts.2, counts.3);
}
