//! Replay only the internal Native ring images admitted by C493.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{host::{Instance, ParameterEvent, ProcessError}, plan::{DelayPolicy, Plan}};
use std::{env, fs, path::Path, process::Command};

const FRAMES: usize = 4096;
const SENTINEL: u32 = 0x7fc0_0493;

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

fn event(offset: usize, value: f32) -> ParameterEvent {
    ParameterEvent { offset: offset as u32, parameter: 0, value }
}

fn right_distance(distance: f32) -> usize {
    if distance.is_nan() { return 1; }
    let clamped = distance.clamp(1.0, 9.0);
    let integer = clamped as usize;
    // These half-integers are exact in every caller rounding mode.
    let midpoint = integer as f32 + 0.5;
    integer + usize::from(clamped > midpoint || (clamped == midpoint && integer % 2 == 1))
}

fn model(input: &[Vec<f32>], outputs: usize, frames: usize, events: &[ParameterEvent]) -> (Vec<Vec<u32>>, Vec<u32>) {
    let mut left = [0i32; 5];
    let mut right = [0i32; 9];
    let mut result = vec![Vec::with_capacity(frames); outputs];
    let mut pending = events.iter().peekable();
    let mut distance = 2.5f32;
    for frame in 0..frames {
        while pending.peek().is_some_and(|next| next.offset as usize == frame) {
            distance = pending.next().unwrap().value;
        }
        // The model uses integer sample histories. Every fixture sum stays exactly representable.
        let a_back = if frame % 4 == 0 { 1 } else { 4 };
        let b_back = right_distance(distance);
        let a = left[(frame + 5 - a_back) % 5];
        let b = right[(frame + 9 - b_back) % 9];
        let a_previous = left[(frame + 4) % 5];
        let main = input.iter().map(|plane| plane[frame] as i32).sum::<i32>() + (frame & 7) as i32 + 1;
        let side = input.last().map_or(0, |plane| plane[frame] as i32) - 2;
        result[0].push(((a + main) as f32).to_bits());
        result[1].push(((b + side) as f32).to_bits());
        for (ch, lane) in result.iter_mut().enumerate().skip(2) {
            let value = a_previous + input[ch][frame] as i32 + ch as i32;
            lane.push((value as f32).to_bits());
        }
        left[frame % 5] = b + main;
        right[frame % 9] = a + side;
        assert!(left[frame % 5].unsigned_abs() < 1 << 20 && right[frame % 9].unsigned_abs() < 1 << 20);
    }
    let rings = [((frames % 5) as u32)].into_iter().chain(left.map(|word| (word as f32).to_bits()))
        .chain([((frames % 9) as u32)]).chain(right.map(|word| (word as f32).to_bits())).collect();
    (result, rings)
}

fn planar_replay(case: &Path, inputs: usize, outputs: usize, backend: &str) -> (usize, usize) {
    let program = musicalqlang::compile(&fs::read_to_string(case.join("planar-ring.aud")).unwrap(), None).unwrap();
    let plan = Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap();
    assert_eq!(plan.delays.iter().map(|ring| ring.capacity).collect::<Vec<_>>(), [5, 9]);
    let input: Vec<Vec<_>> = (0..inputs).map(|ch| (0..FRAMES)
        .map(|frame| ((frame + 3 * ch) % 11) as f32 - 5.0).collect()).collect();
    let events = [event(0, -3.0), event(7, 3.5), event(7, 2.5), event(9, 3.5), event(63, 99.0),
                  event(FRAMES - 1, f32::from_bits(0x7fc0_0493))];
    let (expected, rings) = model(&input, outputs, FRAMES, &events);
    let mut words = 0;
    for (in_place, chunks, mode) in [(false, &[FRAMES][..], 0x1f80), (true, &[7, 56, 1, FRAMES - 65, 1][..], 0xffe5)] {
        let mut instance = unsafe { Instance::load(&case.join(format!("{backend}.dll")), &plan, 48000.0).unwrap() };
        assert_eq!(instance.channels(), Some((inputs, outputs)));
        let mut buffers = vec![vec![f32::from_bits(SENTINEL); FRAMES]; inputs.max(outputs)];
        if in_place { for (to, from) in buffers.iter_mut().zip(&input) { to.copy_from_slice(from); } }
        set_mxcsr(mode);
        let mut start = 0;
        for &length in chunks {
            let stop = start + length;
            let local: Vec<_> = events.iter().filter(|e| (start..stop).contains(&(e.offset as usize)))
                .map(|e| event(e.offset as usize - start, e.value)).collect();
            if in_place {
                let mut lanes: Vec<_> = buffers.iter_mut().map(|lane| &mut lane[start..stop]).collect();
                instance.process_channels_in_place(&mut lanes, &local).unwrap();
            } else {
                let source: Vec<_> = input.iter().map(|lane| &lane[start..stop]).collect();
                let mut destination: Vec<_> = buffers[..outputs].iter_mut().map(|lane| &mut lane[start..stop]).collect();
                instance.process_channels_events(&source, &mut destination, &local).unwrap();
            }
            assert_eq!(mxcsr(), mode);
            start = stop;
        }
        assert_eq!(start, FRAMES);
        for (channel, (lane, want)) in buffers.iter().zip(&expected).enumerate() {
            for (frame, (&actual, &word)) in lane.iter().zip(want).enumerate() {
                assert_eq!(actual.to_bits(), word,
                           "{case:?}, channel={channel}, frame={frame}, in-place={in_place}, actual={actual}, expected={}",
                           f32::from_bits(word));
            }
            words += lane.len();
        }
        assert_eq!(instance.state(), &[FRAMES as u32]);
        assert_eq!(instance.rings(), rings);
        assert_eq!(instance.parameters()[0].to_bits(), SENTINEL);

        let mut refused = events;
        refused.last_mut().unwrap().parameter = 1;
        let source: Vec<_> = input.iter().map(Vec::as_slice).collect();
        let mut destination = vec![vec![f32::from_bits(SENTINEL); FRAMES]; outputs];
        let mut lanes: Vec<_> = destination.iter_mut().map(Vec::as_mut_slice).collect();
        assert_eq!(instance.process_channels_events(&source, &mut lanes, &refused), Err(ProcessError::InvalidEvents));
        assert!(destination.iter().flatten().all(|word| word.to_bits() == SENTINEL));
        assert_eq!(instance.rings(), rings);
        assert_eq!(instance.state(), &[FRAMES as u32]);
        assert_eq!(instance.parameters()[0].to_bits(), SENTINEL);
        assert_eq!(mxcsr(), mode);

        instance.reset();
        assert!(instance.rings().iter().all(|&word| word == 0));
        assert_eq!(instance.state(), &[0]);
        let reset_input: Vec<_> = input.iter().map(|lane| &lane[..8]).collect();
        let mut reset_output = vec![[0.0f32; 8]; outputs];
        let mut reset_lanes: Vec<_> = reset_output.iter_mut().map(|lane| &mut lane[..]).collect();
        instance.process_channels_events(&reset_input, &mut reset_lanes, &events[..3]).unwrap();
        for (lane, want) in reset_output.iter().zip(&expected) {
            assert!(lane.iter().map(|x| x.to_bits()).eq(want[..8].iter().copied()));
        }
        words += outputs * 8;
        assert_eq!(mxcsr(), mode);
    }
    (words, rings.len() * 2)
}

fn cli_render(root: &Path, output: &Path, backend: &str, cli: &Path) -> usize {
    let case = root.join("3-2");
    let run = Command::new(cli).arg("render").arg(case.join("planar-ring.aud"))
        .args(["--backend", backend, "--seconds", "0.001", &format!("--expect-{backend}-image")])
        .arg(case.join(format!("{backend}.dll"))).arg("--out").arg(output).output().unwrap();
    fs::write(output.join("stdout"), &run.stdout).unwrap();
    fs::write(output.join("stderr"), &run.stderr).unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let wav = fs::read(output.join(format!("{backend}.wav"))).unwrap();
    assert_eq!((&wav[..4], &wav[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
    let mut at = 12;
    let data = loop {
        let size = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
        let end = at + 8 + size;
        if &wav[at..at + 4] == b"data" { break &wav[at + 8..end]; }
        at = end + (size & 1);
    };
    let (expected, _) = model(&vec![vec![0.0; 48]; 3], 2, 48, &[]);
    assert_eq!(data.len(), 48 * 2 * 4);
    for (i, bytes) in data.chunks_exact(4).enumerate() {
        assert_eq!(u32::from_le_bytes(bytes.try_into().unwrap()), expected[i % 2][i / 2]);
    }
    data.len() / 4
}

#[test]
#[ignore = "Requires admitted C493 images and a bounded Native DSP launch"]
fn c493_internal_native_planar_rings() {
    let root = env::var_os("C493_ADMITTED_ROOT").unwrap();
    let render = env::var_os("C493_RENDER_OUT").unwrap();
    let cli = env::var_os("C493_AUDIOC").unwrap();
    rings_replay(Path::new(&root), Path::new(&render), "native", Path::new(&cli));
}

#[test]
#[ignore = "Requires admitted C510 ring images and bounded Native DSP launch"]
fn c510_internal_allocated_planar_rings() {
    let root = env::var_os("C510_RINGS_ROOT").unwrap();
    let render = env::var_os("C510_RENDER_OUT").unwrap();
    let cli = env::var_os("C510_AUDIOC").unwrap();
    rings_replay(Path::new(&root), Path::new(&render), "native-allocated", Path::new(&cli));
}

fn rings_replay(root: &Path, render: &Path, backend: &str, cli: &Path) {
    let _restore = RestoreFp(mxcsr());
    let mut observations = (0, 0);
    for (inputs, outputs) in [(0, 2), (3, 2), (8, 8)] {
        let (words, rings) = planar_replay(&root.join(format!("{inputs}-{outputs}")), inputs, outputs, backend);
        observations.0 += words;
        observations.1 += rings;
    }
    set_mxcsr(0x1f80);
    let wav = cli_render(root, render, backend, cli);
    assert_eq!((observations, wav), ((98496, 96), 96));
    println!("{backend} checked {} PCM words, {} terminal ring words, {wav} WAV words, and six no-effect event refusals",
             observations.0, observations.1);
}
