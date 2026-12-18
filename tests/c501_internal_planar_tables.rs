//! Compare the exact admitted internal planar table images with an integer audio model.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{host::{Instance, ParameterEvent, ProcessError}, plan::{DelayPolicy, Plan}, reference::Evaluator};
use std::{env, fs, path::Path, process::Command};

const MAX_BLOCK: usize = 4096;
const SENTINEL: u32 = 0x7fc0_0501;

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

fn event(frame: usize, value: f32) -> ParameterEvent {
    ParameterEvent { offset: frame as u32, parameter: 0, value }
}

fn right_distance(distance: f32, capacity: usize) -> usize {
    if distance.is_nan() { return 1; }
    let clamped = distance.clamp(1.0, capacity as f32);
    let integer = clamped as usize;
    let midpoint = integer as f32 + 0.5;
    integer + usize::from(clamped > midpoint || (clamped == midpoint && integer % 2 == 1))
}

fn model(input: &[Vec<f32>], outputs: usize, frames: usize, capacity: usize, events: &[ParameterEvent]) -> (Vec<Vec<u32>>, Vec<u32>) {
    let steps = [-2, 0, 2, 4, 6];
    let orbit = [0, 2, 4, 6];
    let mut left = [0i32; 5];
    let mut right = vec![0i32; capacity];
    let mut pcm = vec![Vec::with_capacity(frames); outputs];
    let mut pending = events.iter().peekable();
    let mut distance = 2.5_f32;
    for frame in 0..frames {
        while pending.peek().is_some_and(|item| item.offset as usize == frame) {
            distance = pending.next().unwrap().value;
        }
        let phase = (frame & 7) as i32;
        let index = phase - 4;
        let clamped = if phase & 1 == 0 { index } else { index + 7 };
        let clipped = steps[clamped.clamp(0, 4) as usize];
        let wrapped = steps[index.rem_euclid(5) as usize];
        let orbit_index = index.rem_euclid(4) as usize;
        let blend = if phase & 1 == 0 { (orbit[orbit_index] + orbit[(orbit_index + 1) % 4]) / 2 }
            else { orbit[orbit_index] };
        let phase_index = phase as usize / 2;
        let periodic = if phase & 1 == 0 { orbit[phase_index] }
            else { (orbit[phase_index] + orbit[(phase_index + 1) % 4]) / 2 };
        let left_back = if frame % 4 == 0 { 1 } else { 4 };
        let right_back = right_distance(distance, capacity);
        let a = left[(frame + 5 - left_back) % 5];
        let b = right[(frame + capacity - right_back) % capacity];
        let main = input.iter().map(|lane| lane[frame] as i32).sum::<i32>() + phase + 1 + clipped + blend;
        let side = input.last().map_or(0, |lane| lane[frame] as i32) - 2 + wrapped + periodic;
        pcm[0].push(((a + main) as f32).to_bits());
        pcm[1].push(((b + side) as f32).to_bits());
        for (channel, lane) in pcm.iter_mut().enumerate().skip(2) {
            let value = left[(frame + 4) % 5] + input[channel][frame] as i32 + channel as i32;
            lane.push((value as f32).to_bits());
        }
        left[frame % 5] = b + main;
        right[frame % capacity] = a + side;
        assert!(left[frame % 5].unsigned_abs() < 1 << 23 && right[frame % capacity].unsigned_abs() < 1 << 23);
    }
    let rings = [((frames % 5) as u32)].into_iter().chain(left.map(|word| (word as f32).to_bits()))
        .chain([((frames % capacity) as u32)]).chain(right.into_iter().map(|word| (word as f32).to_bits())).collect();
    (pcm, rings)
}

fn validate_model(plan: &Plan, inputs: &[Vec<f32>], reference: &[Vec<u32>], rings: &[u32], controls: &[ParameterEvent]) {
    let mut evaluator = Evaluator::new(plan);
    let mut events = controls.iter().peekable();
    let mut from = vec![0.0; inputs.len()];
    let mut to = vec![0.0; reference.len()];
    for frame in 0..reference[0].len() {
        while events.peek().is_some_and(|event| event.offset as usize == frame) {
            let event = events.next().unwrap();
            evaluator.parameters_mut()[event.parameter as usize] = event.value;
        }
        for (sample, lane) in from.iter_mut().zip(inputs) { *sample = lane[frame]; }
        evaluator.tick_channels(plan, &from, 48000.0, &mut to);
        for (&actual, lane) in to.iter().zip(reference) {
            assert_eq!(actual.to_bits(), lane[frame], "independent model frame {frame}");
        }
    }
    assert_eq!(evaluator.rings(), rings);
}

#[test]
fn exact_half_distance_is_independent_of_caller_mxcsr() {
    let _restore = RestoreFp(mxcsr());
    for mode in [0x1f80, 0xffe5] {
        set_mxcsr(mode);
        let current = std::hint::black_box(3.5_f32);
        let previous = current.round_ties_even() as usize;
        assert_eq!(right_distance(current, 9), 4);
        assert_eq!(right_distance(std::hint::black_box(2.5), 9), 2);
        println!("C501 caller MXCSR {mode:#x}: previous round_ties_even produced {previous}, exact midpoint produced 4");
    }
}

fn compare(root: &Path, shape: &str, inputs: usize, outputs: usize, capacity: usize, stem: &str) -> (usize, usize) {
    let case = root.join(shape);
    let source = fs::read_to_string(case.join("table-ring.aud")).unwrap();
    let plan = Plan::lower_with_delays(&musicalqlang::compile(&source, None).unwrap(), DelayPolicy::Ring).unwrap();
    assert_eq!(plan.delays.iter().map(|delay| delay.capacity as usize).collect::<Vec<_>>(), [5, capacity]);
    let frames = if capacity == 96000 { 98321 } else { MAX_BLOCK };
    let inputs: Vec<_> = (0..inputs).map(|ch| (0..frames).map(|frame| ((frame + 3 * ch) % 11) as f32 - 5.0).collect()).collect();
    let mut events = vec![event(0, -3.0), event(7, 3.5), event(7, 2.5), event(9, 3.5), event(63, 99.0)];
    if capacity == 96000 { events.push(event(95999, 96000.0)); }
    events.push(event(frames - 1, f32::from_bits(SENTINEL)));
    let (reference, rings) = model(&inputs, outputs, frames, capacity, &events);
    if capacity == 96000 { assert_ne!(reference[1][95999], reference[1][96000]); }
    validate_model(&plan, &inputs, &reference, &rings, &events);

    for (in_place, mode) in [(false, 0x1f80), (true, 0xffe5)] {
        let mut host = unsafe { Instance::load(&case.join(format!("{stem}.dll")), &plan, 48000.0).unwrap() };
        let mut out = vec![vec![f32::from_bits(SENTINEL); frames]; inputs.len().max(outputs)];
        if in_place { for (to, from) in out.iter_mut().zip(&inputs) { to.copy_from_slice(from); } }
        set_mxcsr(mode);
        let mut at = 0;
        while at < frames {
            let bound = if in_place { [7, 56, 1, 2033][at % 4] } else { MAX_BLOCK };
            let end = (at + bound).min(frames);
            let local: Vec<_> = events.iter().filter(|e| (at..end).contains(&(e.offset as usize)))
                .map(|e| event(e.offset as usize - at, e.value)).collect();
            if in_place {
                let mut lanes: Vec<_> = out.iter_mut().map(|lane| &mut lane[at..end]).collect();
                host.process_channels_in_place(&mut lanes, &local).unwrap();
            } else {
                let from: Vec<_> = inputs.iter().map(|lane| &lane[at..end]).collect();
                let mut to: Vec<_> = out[..outputs].iter_mut().map(|lane| &mut lane[at..end]).collect();
                host.process_channels_events(&from, &mut to, &local).unwrap();
            }
            assert_eq!(mxcsr(), mode);
            at = end;
        }
        for (channel, (actual, expected)) in out.iter().zip(&reference).enumerate() {
            for (frame, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
                assert_eq!(actual.to_bits(), expected, "{shape} channel {channel} frame {frame} in_place={in_place}");
            }
        }
        assert_eq!(host.rings(), rings);
        assert_eq!(host.state(), &[frames as u32]);
        assert_eq!(host.parameters()[0].to_bits(), SENTINEL);
        let mut invalid = event(MAX_BLOCK - 1, 7.0);
        invalid.parameter = 1;
        let from: Vec<_> = inputs.iter().map(|lane| &lane[..MAX_BLOCK]).collect();
        let mut sentinels = vec![vec![f32::from_bits(SENTINEL); MAX_BLOCK]; outputs];
        let mut to: Vec<_> = sentinels.iter_mut().map(Vec::as_mut_slice).collect();
        assert_eq!(host.process_channels_events(&from, &mut to, &[event(0, 1.0), invalid]), Err(ProcessError::InvalidEvents));
        assert_eq!(host.rings(), rings);
        assert_eq!(host.state(), &[frames as u32]);
        assert_eq!(host.parameters()[0].to_bits(), SENTINEL);
        assert!(sentinels.iter().flatten().all(|value| value.to_bits() == SENTINEL));
        assert_eq!(mxcsr(), mode);
        host.reset();
        assert!(host.rings().iter().all(|&word| word == 0));
        assert_eq!(host.state(), &[0]);
    }
    (frames * outputs * 2, rings.len() * 2)
}

fn cli_replay(root: &Path, output: &Path, cli: &Path, backend: &str, stem: &str, cache: Option<&Path>) {
    let case = root.join("3-2");
    let mut command = Command::new(cli);
    command.arg("render").arg(case.join("table-ring.aud")).args(["--backend", backend]);
    if backend == "native" { command.args(["--native-scratch-tables", "on"]); }
    if let Some(cache) = cache { command.arg("--cache").arg(cache); }
    let run = command.args(["--seconds", "0.001", &format!("--expect-{backend}-image")])
        .arg(case.join(format!("{stem}.dll"))).arg("--out").arg(output).output().unwrap();
    fs::write(output.join("stdout"), &run.stdout).unwrap();
    fs::write(output.join("stderr"), &run.stderr).unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    if cache.is_some() { assert!(String::from_utf8_lossy(&run.stdout).contains("cache: hit;")); }
    let wav = fs::read(output.join(format!("{stem}.wav"))).unwrap();
    assert_eq!((&wav[..4], &wav[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
    let mut at = 12;
    let data = loop {
        let len = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
        if &wav[at..at + 4] == b"data" { break &wav[at + 8..at + 8 + len]; }
        at += 8 + len + (len & 1);
    };
    let (expected, _) = model(&vec![vec![0.0; 48]; 3], 2, 48, 9, &[]);
    assert_eq!(data.len(), 384);
    for (i, bytes) in data.chunks_exact(4).enumerate() {
        assert_eq!(u32::from_le_bytes(bytes.try_into().unwrap()), expected[i % 2][i / 2]);
    }
}

#[test]
#[ignore = "requires exact admitted C501 images and a bounded Native DSP launch"]
fn c501_internal_planar_tables() {
    let root = env::var_os("C501_ADMITTED_ROOT").unwrap();
    let output = env::var_os("C501_RENDER_OUT").unwrap();
    let cli = env::var_os("C501_AUDIOC").unwrap();
    let _restore = RestoreFp(mxcsr());
    planar_replay(Path::new(&root), Path::new(&output), Path::new(&cli), "native", "native-tables", None);
}

#[test]
#[ignore = "requires exact admitted C512 images and a bounded Native DSP launch"]
fn c512_internal_allocated_planar_tables() {
    let root = env::var_os("C512_ADMITTED_ROOT").unwrap();
    let output = env::var_os("C512_RENDER_OUT").unwrap();
    let cli = env::var_os("C512_AUDIOC").unwrap();
    let cache = env::var_os("C512_RENDER_CACHE").unwrap();
    let scratch = env::var_os("C512_SCRATCH_IMAGE").unwrap();
    let root = Path::new(&root);
    let output = Path::new(&output);
    let cli = Path::new(&cli);
    let _restore = RestoreFp(mxcsr());
    planar_replay(root, output, cli, "native-allocated", "native-allocated-tables", Some(Path::new(&cache)));

    let unused = root.join("unused");
    let source = fs::read_to_string(unused.join("table-ring.aud")).unwrap();
    let plan = Plan::lower(&musicalqlang::compile(&source, None).unwrap()).unwrap();
    let mut instance = unsafe { Instance::load(&unused.join("native-allocated-tables.dll"), &plan, 48000.0).unwrap() };
    let input = [0x8000_0000, SENTINEL, 0x0000_0001, 0xff7f_ffff].map(f32::from_bits);
    let (mut left, mut right) = ([0.0; 4], [0.0; 4]);
    instance.process_channels(&[&input], &mut [&mut left, &mut right]).unwrap();
    assert_eq!(left.map(f32::to_bits), input.map(f32::to_bits));
    assert_eq!(right.map(f32::to_bits), input.map(f32::to_bits));

    let wrong = output.join("wrong-image");
    let run = Command::new(cli).arg("render").arg(root.join("3-2/table-ring.aud"))
        .args(["--backend", "native-allocated", "--seconds", "0.001", "--expect-native-allocated-image"])
        .arg(scratch).arg("--out").arg(&wrong).output().unwrap();
    fs::write(wrong.join("stdout"), &run.stdout).unwrap();
    fs::write(wrong.join("stderr"), &run.stderr).unwrap();
    assert!(!run.status.success() && String::from_utf8_lossy(&run.stderr).contains("refusing to load"));
    assert!(!wrong.join("native-allocated-tables.wav").exists());
    println!("C512 preserved eight unused-table PCM words and refused a same-Plan scratch image");
}

fn planar_replay(root: &Path, output: &Path, cli: &Path, backend: &str, stem: &str, cache: Option<&Path>) {
    let (mut pcm, mut ring) = (0, 0);
    for (shape, inputs, outputs, capacity) in [("0-2", 0, 2, 9), ("3-2", 3, 2, 9), ("8-8", 8, 8, 9),
                                                ("3-2-large", 3, 2, 96000)] {
        let (samples, state) = compare(root, shape, inputs, outputs, capacity, stem);
        pcm += samples;
        ring += state;
    }
    set_mxcsr(0x1f80);
    cli_replay(root, output, cli, backend, stem, cache);
    assert_eq!((pcm, ring), (491588, 192110));
    println!("C501 matched {pcm} PCM words and {ring} terminal ring words, 96 CLI WAV words and eight no-effect event refusals");
}
