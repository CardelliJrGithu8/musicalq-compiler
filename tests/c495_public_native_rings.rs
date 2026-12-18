//! Public exact-size ring replay for the C495 admitted images.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Event, Module}, ir::Program};
use std::{env, fs, path::Path, ptr};

const FRAMES: usize = 4096;
const SENTINEL: u32 = 0x7fc0_0495;

fn mxcsr() -> u32 {
    let mut value = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags)); }
}

struct RestoreFp(u32);
impl Drop for RestoreFp { fn drop(&mut self) { set_mxcsr(self.0); } }

fn automation() -> [Event; 6] {
    [(0, -3.0), (7, 3.5), (7, 2.5), (9, 3.5), (63, 99.0), (4095, f32::from_bits(SENTINEL))]
        .map(|(offset, value)| Event { offset, index: 0, value })
}

fn model(inputs: &[Vec<f32>], outputs: usize, capacity: usize) -> (Vec<Vec<u32>>, Vec<u32>) {
    let mut left = [0i32; 5];
    let mut right = vec![0i32; capacity];
    let mut pcm = vec![Vec::with_capacity(FRAMES); outputs];
    for frame in 0..FRAMES {
        let a_back = if frame % 4 == 0 { 1 } else { 4 };
        // Independently reduce the fixed automation schedule, including the
        // final write at frame 7 and the NaN policy at frame 4095.
        let b_back = match frame { 0..=6 | 4095 => 1, 7..=8 => 2, 9..=62 => 4, _ => 99.min(capacity) };
        let a = left[(frame + 5 - a_back) % 5];
        let b = right[(frame + capacity - b_back) % capacity];
        let a_prev = left[(frame + 4) % 5];
        let main = inputs.iter().map(|lane| lane[frame] as i32).sum::<i32>() + (frame & 7) as i32 + 1;
        let side = inputs.last().map_or(0, |lane| lane[frame] as i32) - 2;
        pcm[0].push(((a + main) as f32).to_bits());
        pcm[1].push(((b + side) as f32).to_bits());
        for (channel, lane) in pcm.iter_mut().enumerate().skip(2) {
            lane.push(((a_prev + inputs[channel][frame] as i32 + channel as i32) as f32).to_bits());
        }
        left[frame % 5] = b + main;
        right[frame % capacity] = a + side;
    }
    let rings = [(FRAMES % 5) as u32, (FRAMES % capacity) as u32].into_iter()
        .chain(left.into_iter().chain(right).map(|word| (word as f32).to_bits())).collect();
    (pcm, rings)
}

fn raw_checks(module: &Module, program: &Program, input: &[Vec<f32>], outputs: usize, events: bool) -> usize {
    let exports = unsafe { module.exports() };
    let words = program.state_bytes() / 4;
    let bytes = program.state_bytes() as u32;
    let mut data = vec![SENTINEL; words + 2];
    let state = data.as_mut_ptr();
    let prepare = exports.prepare;
    let process = exports.process_channels.unwrap();
    assert_eq!(unsafe { prepare(state, bytes - 4, 48000.0, FRAMES as u32) }, 1);
    assert!(data.iter().all(|&word| word == SENTINEL));
    assert_eq!(unsafe { prepare(state, bytes, 48000.0, FRAMES as u32) }, 0);
    assert_eq!(data[4], bytes);
    assert_eq!(&data[5..7], &[0, 2.5f32.to_bits()]);
    assert!(data[7..words].iter().all(|&word| word == 0));
    assert_eq!(&data[words..], &[SENTINEL; 2]);

    // Header size is checked even on zero-frame and lifecycle paths.
    data[4] = bytes - 4;
    let malformed = data.clone();
    assert_eq!(unsafe { process(state, ptr::null(), ptr::null(), 0) }, 1);
    assert_eq!(unsafe { (exports.reset)(state) }, 1);
    assert_eq!(unsafe { (exports.set_param)(state, 0, 0.5) }, 1);
    assert_eq!(unsafe { (exports.release)(state) }, 1);
    if let Some(event_process) = exports.process_channels_events {
        assert_eq!(unsafe { event_process(state, ptr::null(), ptr::null(), 0, ptr::null(), 0) }, 1);
    }
    assert_eq!(data, malformed);
    data[4] = bytes;
    let prepared = data.clone();
    assert_eq!(unsafe { process(state, ptr::null(), ptr::null(), 0) }, 0);
    assert_eq!(data, prepared);

    let from: Vec<_> = input.iter().map(|lane| lane.as_ptr()).collect();
    let input_ptr = if input.is_empty() { ptr::null() } else { from.as_ptr() };
    let mut output = vec![vec![f32::from_bits(SENTINEL); FRAMES]; outputs];
    let mut to: Vec<_> = output.iter_mut().map(|lane| lane.as_mut_ptr()).collect();
    let first = to[0];
    // The last public history word is within the state extent even when the
    // history is far larger than the private callback stack.
    to[0] = unsafe { state.add(words - 1) }.cast();
    assert_eq!(unsafe { process(state, input_ptr, to.as_ptr(), 1) }, 3);
    assert_eq!(data, prepared);
    to[0] = first;
    if events {
        let direct = exports.process_channels_events.unwrap();
        let inside_ring = unsafe { state.add(words - 3) }.cast();
        assert_eq!(unsafe { direct(state, input_ptr, to.as_ptr(), 1, inside_ring, 1) }, 4);
        let mut invalid: Vec<_> = (0..FRAMES as u32).map(|offset| Event { offset, index: 0, value: 3.5 }).collect();
        invalid.last_mut().unwrap().index = 1;
        assert_eq!(unsafe { direct(state, input_ptr, to.as_ptr(), FRAMES as u32, invalid.as_ptr(), FRAMES as u32) }, 4);
        assert_eq!(data, prepared);
    }
    assert!(output.iter().flatten().all(|sample| sample.to_bits() == SENTINEL));
    assert_eq!(unsafe { (exports.release)(state) }, 0);
    assert_eq!(data[0], 0);
    assert_eq!(&data[1..], &prepared[1..]);
    if events { 9 } else { 6 }
}

#[test]
#[ignore = "Requires exact C495 admitted images and the bounded Native launch"]
fn c495_public_native_planar_rings() {
    let root = env::var_os("C495_ADMITTED_ROOT").unwrap();
    let root = Path::new(&root);
    let _restore = RestoreFp(mxcsr());
    let controls = automation();
    let mut counts = (0, 0, 0, 0);
    for (name, inputs, outputs, capacity) in [("0-2", 0, 2, 9), ("3-2", 3, 2, 9), ("8-8", 8, 8, 9), ("3-2-large", 3, 2, 96000)] {
        let path = root.join(name);
        let program = musicalqlang::compile(&fs::read_to_string(path.join("planar-ring.aud")).unwrap(), None).unwrap();
        assert_eq!(program.delays.iter().map(|d| d.capacity as usize).collect::<Vec<_>>(), [5, capacity]);
        assert_eq!((program.write_index_word(0), program.write_index_word(1), program.ring_word(0), program.ring_word(1)), (7, 8, 9, 14));
        let input: Vec<Vec<_>> = (0..inputs).map(|ch| (0..FRAMES).map(|i| ((i + ch * 3) % 11) as f32 - 5.0).collect()).collect();
        let (expected, ring) = model(&input, outputs, capacity);
        for (variant, direct) in [("ordinary", false), ("events", true)] {
            let image = path.join(variant).join("public-native.dll");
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
                for (channel, (actual, want)) in output.iter().zip(&expected).enumerate() {
                    for (frame, (&sample, &word)) in actual.iter().zip(want).enumerate() {
                        assert_eq!(sample.to_bits(), word, "{name}/{variant} channel {channel} frame {frame}");
                    }
                    counts.1 += actual.len();
                }
                let state = instance.state_bits();
                assert_eq!(state.len() * 4, program.state_bytes());
                assert_eq!(state[3] >> 20, 1);
                assert_eq!(&state[4..7], &[program.state_bytes() as u32, FRAMES as u32, SENTINEL]);
                assert_eq!(&state[7..], ring);
                counts.2 += ring.len();
                assert_eq!(instance.reset(), 0);
                assert_eq!(&instance.state_bits()[5..7], &[0, SENTINEL]);
                assert!(instance.state_bits()[7..].iter().all(|&word| word == 0));
                assert_eq!(mxcsr(), mode);
            }
            counts.3 += raw_checks(&module, &program, &input, outputs, direct);
            assert_eq!(mxcsr(), 0xffe5);
            counts.0 += 1;
        }
    }
    assert_eq!(counts, (8, 229376, 384220, 60));
    println!("C495 verified {} images, {} PCM words, {} ring-state words and {} no-effect raw refusals", counts.0, counts.1, counts.2, counts.3);
}
